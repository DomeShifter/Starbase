use serde_json::json;

use super::*;

fn reply() -> Value {
    json!({
        "current": {"saved": 1_764_072_300, "author": "ann", "name": "", "restored_from": null},
        "versions": [
            {"v": "c.xlsx", "saved": 1_764_070_000, "author": "ann", "name": "", "auto": "before-restore"},
            {"v": "b.xlsx", "saved": 1_764_068_700, "author": "boss", "name": "Final", "summary": "Edited 14 cells"},
            {"v": "a.xlsx", "saved": 1_763_985_600, "author": "", "name": ""},
        ],
        "more": true,
        "can_restore": false,
    })
}

fn editor(list: Listing) -> Client {
    let mut c = Client::default();
    c.show();
    c.take_reqs();
    c.loaded(Ok(Listing { can_restore: true, ..list }), false);
    c
}

#[test]
fn the_reply_becomes_a_listing_and_rows() {
    let p = Listing::parse(&reply());
    assert_eq!(p.versions.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), [CURRENT, "c.xlsx", "b.xlsx", "a.xlsx"]);
    assert!(p.more && !p.can_restore);
    let rows: Vec<VersionRow> = p.versions.iter().enumerate().map(|(i, v)| v.row(i as u64)).collect();
    assert_eq!(rows.iter().map(|r| r.mark).collect::<Vec<_>>(), [Mark::Current, Mark::BeforeRestore, Mark::Named, Mark::Saved]);
    assert_eq!(rows[2].second_line(), "Final");
    assert_eq!(rows[2].summary.as_deref(), Some("Edited 14 cells"));
    assert_eq!(rows[3].who, "Someone");
    assert_eq!(rows[0].time, "12:05");
    assert_eq!(rows[0].date, Ymd::new(2025, 11, 25));
}

#[test]
fn a_reply_without_the_flag_allows_nobody_to_restore() {
    assert!(!Listing::parse(&json!({"current": {}})).can_restore);
    assert!(Listing::parse(&json!({"current": {}, "can_restore": true})).can_restore);
    assert_eq!(Listing::parse_bytes(b"not json").versions.len(), 1, "an unreadable reply is just the current version");
}

#[test]
fn undo_picks_the_newest_before_restore() {
    let mut p = Listing::parse(&reply());
    assert_eq!(p.undo_target().map(|v| v.id.as_str()), Some("c.xlsx"));
    p.versions.push(Version { id: "old.xlsx".into(), auto: BEFORE_RESTORE.into(), ..Version::default() });
    assert_eq!(p.undo_target().map(|v| v.id.as_str()), Some("c.xlsx"), "the newest, not the oldest");
    p.versions.retain(|v| v.auto.is_empty());
    assert!(p.undo_target().is_none());
}

#[test]
fn every_request_has_its_url() {
    let url = |r: Req| request("api/files", "f1", &r);
    assert_eq!(url(Req::Load), Some((Method::Get, "api/files/f1/history".into())));
    assert_eq!(url(Req::Undo), Some((Method::Get, "api/files/f1/history".into())));
    assert_eq!(url(Req::More("a b.xlsx".into())), Some((Method::Get, "api/files/f1/history?before=a%20b.xlsx".into())));
    assert_eq!(url(Req::Show("b.xlsx".into())), Some((Method::Get, "api/files/f1/versions/b.xlsx".into())));
    assert_eq!(url(Req::Copy("b.xlsx".into())), Some((Method::Get, "api/files/f1/versions/b.xlsx".into())));
    assert_eq!(url(Req::Restore("b.xlsx".into())), Some((Method::Post, "api/files/f1/versions/b.xlsx/restore".into())));
    assert_eq!(
        url(Req::Name("b.xlsx".into(), "Mine & Ours".into())),
        Some((Method::Post, "api/files/f1/versions/b.xlsx/name?name=Mine%20%26%20Ours".into()))
    );
    assert_eq!(url(Req::Name("b.xlsx".into(), String::new())), Some((Method::Post, "api/files/f1/versions/b.xlsx/name?name=".into())));
    assert_eq!(url(Req::Show(CURRENT.into())), None, "the file as it is now needs no fetch");
    assert_eq!(url(Req::Close), None);
    assert_eq!(enc("é/?"), "%C3%A9%2F%3F");
    assert_eq!(failure_word(&Req::Undo), "undo failed");
}

#[test]
fn panel_clicks_become_requests() {
    let mut c = Client::default();
    c.show();
    assert_eq!(c.take_reqs(), vec![Req::Load, Req::Show(CURRENT.into())]);
    c.loaded(Ok(Listing { can_restore: true, ..Listing::parse(&reply()) }), false);
    assert!(c.act(vec![Action::Select(2), Action::Select(2)]), "a pick reports it changed the shown version");
    c.act(vec![Action::Restore(2), Action::Name(1, " Mine ".into()), Action::Copy(3), Action::LoadMore, Action::Retry, Action::Undo]);
    assert_eq!(
        c.take_reqs(),
        vec![
            Req::Show("b.xlsx".into()),
            Req::Restore("b.xlsx".into()),
            Req::Name("c.xlsx".into(), "Mine".into()),
            Req::Copy("a.xlsx".into()),
            Req::More("a.xlsx".into()),
            Req::Load,
            Req::Undo
        ]
    );
    assert_eq!(c.panel.selected, Some(2));
    assert!(c.panel.restoring);
    c.loaded(Ok(Listing { versions: vec![Version { id: "z.xlsx".into(), ..Version::default() }], more: false, can_restore: true }), true);
    assert_eq!(c.list.as_ref().map(Vec::len), Some(5), "the next page is added below");
    assert!(c.restored("b.xlsx").len() > 1);
    assert!(!c.open && c.panel.toast.is_some());
    c.show();
    assert!(c.panel.toast.is_some(), "opening history again keeps the Undo message");
}

#[test]
fn viewers_cannot_restore_or_name_and_the_current_cannot_be_restored() {
    let mut c = Client::default();
    c.show();
    c.take_reqs();
    c.loaded(Ok(Listing::parse(&reply())), false);
    c.act(vec![Action::Restore(2), Action::Name(2, "x".into()), Action::Select(2)]);
    assert_eq!(c.take_reqs(), vec![Req::Show("b.xlsx".into())]);
    assert!(!c.panel.can_restore && !c.panel.restoring);
    let mut e = editor(Listing::parse(&reply()));
    e.act(vec![Action::Restore(0)]);
    assert!(e.take_reqs().is_empty(), "the file as it is now is not restorable");
}

#[test]
fn a_gone_version_falls_back_to_current_and_close_asks_to_go_back() {
    let mut c = Client::default();
    c.show();
    c.select("b.xlsx");
    c.take_reqs();
    c.loaded(Ok(Listing { versions: vec![Version { id: CURRENT.into(), ..Version::default() }], more: false, can_restore: true }), false);
    assert_eq!(c.selected, CURRENT);
    c.act(vec![Action::Close]);
    assert!(!c.open);
    assert_eq!(c.take_reqs(), vec![Req::Show(CURRENT.into()), Req::Close]);
    assert_eq!(c.loaded(Err("down".into()), false), Some("down".into()));
    assert!(c.panel.error);
}

#[test]
fn dates_and_month_words() {
    let now = 1_764_072_300; // 25 Nov 2025, 12:05 UTC
    assert_eq!(day_heading(now - 3600, now), "Today");
    assert_eq!(day_heading(now - 86_400, now), "Yesterday");
    assert_eq!(day_heading(now - 20 * 86_400, now), "November 2025");
    assert_eq!(when_at(0, now), "1 January 1970, 00:00");
    assert_eq!(when_at(now - 3600, now), "25 November, 11:05");
    assert_eq!(civil(1_767_225_599), (2025, 12, 31, 23, 59), "Dec 31, last minute");
    assert_eq!(civil(1_767_225_600), (2026, 1, 1, 0, 0), "rolls into the new year");
    assert_eq!(civil(-1), (1969, 12, 31, 23, 59), "before 1970");
    assert_eq!(civil(1_709_164_800), (2024, 2, 29, 0, 0), "leap day");
    assert_eq!(day_heading(1_767_225_599, 1_767_225_600 + 100), "Yesterday");
}

#[test]
fn a_slides_reply_reads_like_the_others() {
    // Slides' server sends `number` too; the shared reader ignores it and keys by place.
    let p = Listing::parse(&json!({
        "current": {"saved": 3600, "author": "ann"},
        "versions": [
            {"v": "v3.pptx", "number": 3, "saved": 120, "author": "bob", "name": "Final"},
            {"v": "v2.pptx", "number": 2, "saved": 60, "author": "", "auto": "before-restore"},
            {"v": "v1.pptx", "number": 1, "saved": 0, "summary": "Changed 2 slides"},
            {"nov": true}
        ],
        "more": true,
    }));
    assert!(p.more && !p.can_restore, "a reply without the flag is read only");
    assert_eq!(p.versions.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), [CURRENT, "v3.pptx", "v2.pptx", "v1.pptx"]);
    assert_eq!(p.undo_target().map(|v| v.id.as_str()), Some("v2.pptx"));
    let rows: Vec<_> = p.versions.iter().enumerate().map(|(i, v)| v.row(i as u64)).collect();
    assert_eq!(rows[1].name.as_deref(), Some("Final"));
    assert_eq!(rows[2].who, "Someone");
    assert_eq!(rows[3].summary.as_deref(), Some("Changed 2 slides"));
}

#[test]
fn the_size_of_each_version_is_read() {
    let l = Listing::parse(&json!({"current": {"saved": 5, "size": 3}, "versions": [{"v": "a", "saved": 3, "size": 2048}]}));
    assert_eq!(l.versions.iter().map(|v| v.size).collect::<Vec<_>>(), vec![3, 2048]);
}

#[test]
fn a_server_day_reads_as_day_and_month() {
    assert_eq!(iso_day_words_at("2026-12-04", 2026), "4 Dec");
    assert_eq!(iso_day_words_at("2026-01-31", 2026), "31 Jan");
    assert_eq!(iso_day_words_at("2025-06-09", 2026), "9 Jun 2025");
    for bad in ["", "soon", "2026-13-01", "2026-12", "2026-12-04-1", "2026-00-10", "2026-05-40"] {
        assert_eq!(iso_day_words_at(bad, 2026), "", "{bad:?} shows nothing");
    }
}

/// card 237: a share made at 00:30 UK summer time (23:30 UTC the day before) shows the person's own day.
#[test]
fn a_share_made_just_after_midnight_uk_summer_time_shows_that_day() {
    let made = 1780356600.0; // 2026-06-01 23:30 UTC = 2 June 00:30 BST
    assert_eq!(secs_day_words_at(made, 3600, 2026), "2 Jun", "UK summer time: the local day");
    assert_eq!(secs_day_words_at(made, 0, 2026), "1 Jun", "UTC would say the day before");
    assert_eq!(secs_day_words_at(made, 3600, 2027), "2 Jun 2026", "other years show the year");
}

/// card 113: a comment's time reads "Today, 09:12" as the mockup shows it, and the file's ISO
/// moment reads back to the same second (Excel's dT has no zone: UTC).
#[test]
fn a_comment_time_reads_like_the_mockup() {
    let now = iso_secs("2026-12-20T15:00:00Z").unwrap();
    let utc: fn(i64) -> (i64, i64, i64, i64, i64) = civil;
    assert_eq!(comment_when_at(iso_secs("2026-12-20T09:12:00Z").unwrap(), now, utc), "Today, 09:12");
    assert_eq!(comment_when_at(iso_secs("2026-12-19T17:40:59Z").unwrap(), now, utc), "Yesterday, 17:40");
    assert_eq!(comment_when_at(iso_secs("2026-12-02T08:05:00Z").unwrap(), now, utc), "2 December, 08:05");
    assert_eq!(comment_when_at(iso_secs("2025-12-20T09:12:00Z").unwrap(), now, utc), "20 December 2025, 09:12");
    // Round trip through what the app writes.
    assert_eq!(iso_utc(now), "2026-12-20T15:00:00Z");
    assert_eq!(iso_secs(&iso_utc(1_766_243_525)), Some(1_766_243_525));
    assert_eq!(iso_secs("1970-01-01T00:00:00Z"), Some(0));
    // Excel's own forms: a fraction, no zone; and an offset.
    assert_eq!(iso_secs("2026-12-20T09:12:00.25"), iso_secs("2026-12-20T09:12:00Z"));
    assert_eq!(iso_secs("2026-12-20T10:12:00+01:00"), iso_secs("2026-12-20T09:12:00Z"));
    assert_eq!(iso_secs("2026-12-20T08:12:00-01:00"), iso_secs("2026-12-20T09:12:00Z"));
    // Not a moment: nothing (the card then shows no time, never a guess).
    for bad in [
        "",
        "2026-12-20",
        "yesterday",
        "2026-13-20T09:12:00Z",
        "2026-12-20 09:12:00",
        "2026-12-20T09:12:00X",
        "2026-12-20T09:12:00+1é:00",
        "2026-12-20T09:12:00.",
    ] {
        assert_eq!(iso_secs(bad), None, "{bad}");
    }
}
