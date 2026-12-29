//! Card 640: the words beside a file's name.

use super::*;

/// 12 Dec 2026, 14:05:00 UTC.
const NOW: i64 = 1_797_084_300;
const DAY: i64 = 86_400;

fn at(seconds_ago: i64, by: By) -> Option<LastSave> {
    LastSave::new(NOW - seconds_ago, by)
}

fn saved(seconds_ago: i64) -> String {
    chip(&Info { last: at(seconds_ago, By::Unknown), ..Info::new(Kind::Saved) }, NOW, 0)
}

#[test]
fn the_short_text_counts_from_the_last_save_then_gives_the_date() {
    assert_eq!(date_time(NOW, 0), "12 Dec 2026, 14:05");
    for (ago, words) in [
        (0, "Saved just now"),
        (59, "Saved just now"),
        (60, "Saved 1 min ago"),
        (5 * 60, "Saved 5 min ago"),
        (3599, "Saved 59 min ago"),
        (3600, "Saved 1 h ago"),
        (DAY - 1, "Saved 23 h ago"),
        (DAY, "Saved 11 Dec"),
        (7 * DAY, "Saved 5 Dec"),
        (365 * DAY, "Saved 12 Dec 2025"),
    ] {
        assert_eq!(saved(ago), words, "{ago} s ago");
    }
}

/// This computer's clock may be behind the server's.
#[test]
fn a_time_in_the_future_is_just_now() {
    for ahead in [1, 90, 3 * 3600, 40 * DAY] {
        assert_eq!(saved(-ahead), "Saved just now");
    }
}

/// Never a made-up time: without one from the server the text has none.
#[test]
fn an_unknown_time_is_not_guessed() {
    assert_eq!(LastSave::new(0, By::You), None);
    assert_eq!(chip(&Info::new(Kind::Saved), NOW, 0), "Saved");
    assert_eq!(chip(&Info { local: true, last: at(0, By::You), ..Info::new(Kind::Saved) }, NOW, 0), "Saved on this computer");
}

#[test]
fn dates_are_in_the_local_time_zone() {
    let late = LastSave::new(NOW - DAY + 10 * 3600, By::You).unwrap().at; // 12 Dec 00:05 UTC
    assert_eq!(date_time(late, -60), "11 Dec 2026, 23:05");
    assert_eq!(date(late, NOW, -60), "11 Dec");
    assert_eq!(date(late, NOW, 60), "12 Dec");
}

#[test]
fn every_state_has_its_words() {
    let words: Vec<String> = Kind::ALL.iter().map(|k| chip(&Info::new(*k), NOW, 0)).collect();
    assert_eq!(
        words,
        [
            "Not saved yet",
            "Opening…",
            "Saving…",
            "Saving…",
            "Saved",
            "Offline",
            "Signed out",
            "Can't save",
            "Can't save",
            "Can't save",
            "View only",
            "Comment only"
        ]
    );
    let hooks: std::collections::HashSet<_> = Kind::ALL.iter().map(|k| k.word()).collect();
    assert_eq!(hooks.len(), Kind::ALL.len(), "a word of its own for each state");
}

#[test]
fn pointing_at_it_gives_the_exact_time_and_the_person() {
    let info = |by| Info { last: at(300, by), history: true, ..Info::new(Kind::Saved) };
    assert_eq!(hover(&info(By::You), NOW, 0), ["Last saved 12 Dec 2026, 14:00 by you", "Click for version history"]);
    assert_eq!(hover(&info(By::Name("Ada".into())), NOW, 0)[0], "Last saved 12 Dec 2026, 14:00 by Ada");
    assert_eq!(hover(&info(By::Unknown), NOW, 0)[0], "Last saved 12 Dec 2026, 14:00");
    assert_eq!(hover(&Info::new(Kind::Saved), NOW, 0), ["Saved"], "never empty");
}

/// Trouble says what to do before anything else, and still when it was last saved.
#[test]
fn trouble_comes_with_advice() {
    let lines =
        |kind| hover(&Info { last: at(300, By::You), keeping: Some(Keeping::All), said: "The disk is full.".into(), ..Info::new(kind) }, NOW, 0);
    assert_eq!(lines(Kind::Offline)[0], "Your changes are kept in this browser. Keep this tab open to send them.");
    assert!(lines(Kind::SignedOut)[0].starts_with("Sign in again"));
    assert_eq!(lines(Kind::Problem)[0], "It couldn't be saved: The disk is full.");
    assert!(lines(Kind::Problem)[1].contains("download a copy"), "nothing is tried again: it doesn't say so");
    let kept = hover(&Info { retry: true, ..Info::new(Kind::Problem) }, NOW, 0);
    assert!(kept[1].contains("tried again by itself"));
    assert!(lines(Kind::Refused)[0].contains("download a copy"));
    assert!(lines(Kind::Gone)[0].contains("can't be found where it was") && lines(Kind::Gone)[1].contains("kept in this tab until it is back"));
    for kind in [Kind::Offline, Kind::SignedOut, Kind::Problem, Kind::Refused, Kind::Gone, Kind::ViewOnly, Kind::CommentOnly] {
        assert_eq!(lines(kind).last().unwrap(), "Last saved 12 Dec 2026, 14:00 by you", "{kind:?}");
    }
    let nothing = hover(&Info::new(Kind::Offline), NOW, 0);
    assert_eq!(nothing, ["The server can't be reached. It is tried again by itself."], "no change waits: none is mentioned");
}

#[test]
fn retry_only_where_it_can_help() {
    for kind in Kind::ALL {
        assert_eq!(Info { retry: true, ..Info::new(kind) }.can_retry(), kind == Kind::Problem, "{kind:?}");
        assert!(!Info::new(kind).can_retry(), "{kind:?}: no failed save is kept");
    }
}

#[test]
fn a_failed_save_becomes_one_state() {
    let offline: Result<u16, String> = Err("no network".into());
    for (answer, step, kind) in [
        (Ok(200), Next::Saved, None),
        (Ok(409), Next::KeepHere, Some(Kind::Problem)),
        (Ok(401), Next::SignedOut, Some(Kind::SignedOut)),
        (Ok(403), Next::NotAllowed, Some(Kind::Refused)),
        (offline.clone(), Next::Offline(String::new()), Some(Kind::Offline)),
        (Ok(404), Next::TryAgain(String::new()), Some(Kind::Gone)),
        (Ok(500), Next::TryAgain(String::new()), Some(Kind::Problem)),
    ] {
        assert_eq!(Kind::trouble(&answer, &step, false), kind, "{answer:?}");
    }
    let again = Next::TryAgain(String::new());
    assert_eq!(Kind::trouble(&Ok(404), &again, true), Some(Kind::Problem), "a new file's folder is missing, not the file");
    assert_eq!(Kind::trouble(&offline, &again, false), Some(Kind::Offline), "as Slides words it");
    // A sign-in page answered: not "Offline", so that the words are read.
    let foreign: Result<u16, String> = Err(crate::saved::FOREIGN.into());
    for step in [Next::Offline(crate::saved::FOREIGN.into()), again] {
        assert_eq!(Kind::trouble(&foreign, &step, false), Some(Kind::Problem), "{step:?}");
    }
}

#[test]
fn s349h_only_a_foreign_answer_takes_the_offline_bar_away() {
    let mut f = Facts::default();
    assert!(!f.foreign(), "nothing was saved yet");
    for (said, foreign) in [("TypeError: Failed to fetch", false), (crate::saved::FOREIGN, true), ("no answer", false)] {
        f.answered(&Err(said.into()), &Next::Offline(said.into()), said, false);
        assert_eq!(f.foreign(), foreign, "{said}");
    }
    f.answered(&Err(crate::saved::FOREIGN.into()), &Next::Offline(crate::saved::FOREIGN.into()), crate::saved::FOREIGN, false);
    f.answered(&Ok(200), &Next::Saved, "", false);
    assert!(!f.foreign(), "saved");
}

#[test]
fn a_page_keeps_the_facts() {
    let mut f = Facts::default();
    assert_eq!(f.failed("Not saved: the version is unknown"), (Kind::Problem, "the version is unknown".to_string()));
    f.answered(&Ok(500), &Next::TryAgain(String::new()), "disk full", false);
    assert_eq!(f.failed("Not saved (disk full). Trying again"), (Kind::Problem, "disk full".to_string()));
    f.answered(&Ok(200), &Next::Saved, "", false);
    assert_eq!(f.failed("x").0, Kind::Problem, "an earlier answer is not kept");
    f.gone = true;
    assert!(f.back_online(1) && !f.back_online(1), "once for each time");
    f.opened(LastSave::new(5, By::You));
    assert!(!f.gone && !f.back_online(1) && f.last.is_some());
}

#[cfg(feature = "settings")]
#[test]
fn the_servers_facts_are_read() {
    let read = |t: &str| LastSave::from_header(Some(t));
    assert_eq!(read(r#"{"at":5,"by":"Ada","you":false}"#), LastSave::new(5, By::Name("Ada".into())));
    assert_eq!(read(r#"{"at":5,"by":"Ada","you":true}"#), LastSave::new(5, By::You));
    assert_eq!(read(r#"{"at":5}"#), LastSave::new(5, By::Unknown));
    for bad in ["", "{}", r#"{"at":0}"#, r#"{"at":"5"}"#] {
        assert_eq!(read(bad), None, "{bad}");
    }
    assert_eq!(LastSave::from_header(None), None);
    let answer: serde_json::Value = serde_json::from_str(r#"{"version":"1","last_save":{"at":5,"by":"Ada","you":true}}"#).unwrap();
    assert_eq!(LastSave::from_answer(&answer), LastSave::new(5, By::You));
    assert_eq!(LastSave::from_answer(&serde_json::Value::Null), None);
}

/// The words are made here only: an editor hands over facts. (Drive's own lists are not the text beside
/// a file's name; Kanban and Notes follow in their own change.)
#[test]
fn no_editor_words_it_itself() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let ours = ["just now\"", " min ago", " h ago", "Can't save\"", "Comment only\"", "Signed out\"", "Saved on this computer\"", "fn ago("];
    let mut found = Vec::new();
    let mut read = 0;
    for app in ["../stardocs/app/src", "../slides/app/src", "app/src"] {
        for entry in std::fs::read_dir(root.join(app)).expect(app).flatten() {
            let path = entry.path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if !name.ends_with(".rs") || name.ends_with("_tests.rs") {
                continue;
            }
            read += 1;
            let text = std::fs::read_to_string(&path).unwrap();
            let code = text.split("\nmod tests {").next().unwrap_or_default();
            for (n, line) in code.lines().enumerate().filter(|(_, l)| !l.trim_start().starts_with("//")) {
                found.extend(ours.iter().filter(|w| line.contains(**w)).map(|w| format!("{app}/{name}:{}: {w}", n + 1)));
            }
        }
    }
    assert!(read > 50, "the apps' sources were read: {read}");
    assert_eq!(found, Vec::<String>::new(), "say it with starbase_design::saved instead");
}

/// The page that lost its file is still read-only when the file is back: it says why, and what to do.
#[test]
fn a_file_that_came_back_says_load_the_page_again() {
    let mut facts = Facts::default();
    facts.asked(true, true);
    assert_eq!(facts.back(), None, "never gone");
    facts.asked(false, true);
    assert!(facts.gone);
    assert_eq!(facts.back(), None, "still gone");
    // Asked again: the page is read-only by now.
    facts.asked(false, false);
    facts.asked(true, false);
    assert!(!facts.gone);
    let info = Info { why: facts.back().unwrap().into(), ..Info::new(Kind::ViewOnly) };
    assert!(hover(&info, NOW, 0)[0].starts_with("This file is back. Load this page again to change it"));
    facts.opened(None);
    assert_eq!(facts.back(), None, "loaded again");

    let mut reader = Facts::default();
    reader.asked(false, false);
    reader.asked(true, false);
    assert_eq!(reader.back(), None, "a reader could not change it before either");
}
