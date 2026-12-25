//! Card 148 step 2e: a Kanban board's Bin list through the real `api/files` routes (class 10):
//! an old tab's save can't lose it, and the server stamps who binned a card and when.

use super::notes_bin_items_tests::two;
use super::tests::{cookie_of, post, send};
use super::*;

async fn upload(app: &Shared, ip: &str, cookie: &str, name: &str, board: &Value) -> String {
    let r = send(app, ip, "POST", &format!("/api/files?name={name}&as_is=1"), cookie, &[], serde_json::to_vec(board).unwrap()).await;
    assert!(r.status < 300, "upload: {} {:?}", r.status, r.json);
    r.json["id"].as_str().unwrap().to_string()
}

async fn save(app: &Shared, ip: &str, cookie: &str, id: &str, board: &Value) -> u16 {
    send(app, ip, "PUT", &format!("/api/files/{id}"), cookie, &[("if-match", "*")], serde_json::to_vec(board).unwrap()).await.status
}

async fn read(app: &Shared, ip: &str, cookie: &str, id: &str) -> Value {
    let got = send(app, ip, "GET", &format!("/api/files/{id}"), cookie, &[], vec![]).await;
    assert_eq!(got.status, 200);
    serde_json::from_slice(&got.bytes).unwrap()
}

/// An editor (bob, "Can edit" on ann's board) bins a card with a made-up time and name: the
/// server records bob (name and account id), its own time and the column. Then a tab from before
/// the Bin saves the board without a `bin` list: the binned card is still there afterwards.
#[tokio::test]
async fn an_old_tab_save_keeps_the_boards_bin_through_the_route() {
    let (app, ip, ann, bob) = two().await;
    let board = json!({"columns": [{"name": "To do", "limit": null, "cards": [{"uid": 1, "title": "Keep", "description": "", "label": "", "due": "", "checklist": []}, {"uid": 2, "title": "Bin me", "description": "", "label": "", "due": "", "checklist": []}]}]});
    let id = upload(&app, &ip, &ann, "Bin-plan.kanban", &board).await;
    let g = post(&app, &ip, &format!("/api/files/{id}/sharing"), &ann, json!({"people": {"bob": "edit"}})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);

    let before = store::now() as i64;
    let binned = json!({"columns": [{"name": "To do", "limit": null, "cards": [{"uid": 1, "title": "Keep", "description": "", "label": "", "due": "", "checklist": []}]}],
        "bin": [{"uid": 2, "title": "Bin me", "description": "", "label": "", "due": "", "checklist": [], "binned": "1999-01-01T00:00:00Z", "deleted_by": "ann", "deleted_by_id": "x", "from": "Done"}]});
    assert!(save(&app, &ip, &bob, &id, &binned).await < 300);
    let got = read(&app, &ip, &ann, &id).await;
    let card = &got["bin"][0];
    assert_eq!((card["title"].as_str(), card["deleted_by"].as_str(), card["from"].as_str()), (Some("Bin me"), Some("bob"), Some("To do")));
    assert_eq!(card["deleted_by_id"].as_str(), Some(auth::account_id(&app.store, "bob").as_str()));
    assert_ne!(card["deleted_by_id"].as_str(), Some(""));
    let stamp = card["binned"].as_str().unwrap();
    let low = format!("{}Z", photos::routes::iso(before - 1));
    let high = format!("{}Z", photos::routes::iso(store::now() as i64 + 1));
    assert!(low.as_str() <= stamp && stamp <= high.as_str(), "server time, not the browser's: {stamp}");

    // A tab from before the Bin: no `bin` list, its own edit.
    let old_tab = json!({"columns": [{"name": "To do", "limit": null, "cards": [{"uid": 1, "title": "Keep edited", "description": "", "label": "", "due": "", "checklist": []}]}]});
    assert!(save(&app, &ip, &ann, &id, &old_tab).await < 300);
    let after = read(&app, &ip, &ann, &id).await;
    assert_eq!(after["columns"][0]["cards"][0]["title"], "Keep edited");
    assert_eq!(after["bin"], got["bin"], "the Bin survives a save that leaves it out");

    // Review M1/M3 through the route: a body that isn't a board, or a Bin entry that isn't a card,
    // is refused with a reason and the stored board is unchanged.
    for bad in [json!([]), json!({"columns": [], "bin": [{"uid": 5}]})] {
        let r = send(&app, &ip, "PUT", &format!("/api/files/{id}"), &bob, &[("if-match", "*")], serde_json::to_vec(&bad).unwrap()).await;
        assert_eq!(r.status, 400, "{bad}: {:?}", r.json);
        assert!(r.json["error"].as_str().is_some_and(|e| !e.is_empty()));
        assert_eq!(read(&app, &ip, &ann, &id).await, after, "{bad} changed nothing");
    }
}

/// Review N2 + T1: when the stored board can't be read (an injected read error inside
/// read_board), the save is refused with 503 exactly and nothing on disk changes.
#[tokio::test]
async fn an_unreadable_stored_board_refuses_the_save_through_the_route() {
    let (app, ip, ann, _bob) = two().await;
    let board = json!({"columns": [], "bin": [card(9, "kept")]});
    let id = upload(&app, &ip, &ann, "Unreadable.kanban", &board).await;
    let path = app.store.full(&app.store.path_of(&id).unwrap().unwrap());
    let before = std::fs::read(&path).unwrap();
    kanbanbin::FAIL_READ.lock().unwrap().push(path.clone());
    let r = send(&app, &ip, "PUT", &format!("/api/files/{id}"), &ann, &[("if-match", "*")], br#"{"columns":[]}"#.to_vec()).await;
    let op = post(&app, &ip, &format!("/api/files/{id}/kanban/9/forget"), &ann, json!({})).await;
    kanbanbin::FAIL_READ.lock().unwrap().retain(|p| p != &path);
    assert_eq!(r.status, 503, "{:?}", r.json);
    assert_eq!(op.status, 503, "{:?}", op.json);
    assert_eq!(std::fs::read(&path).unwrap(), before, "nothing written");
}

fn card(uid: u64, title: &str) -> Value {
    json!({"uid": uid, "title": title, "number": uid, "description": "", "label": "", "due": "", "checklist": []})
}

async fn op(app: &Shared, ip: &str, cookie: &str, id: &str, uid: u64, what: &str) -> (u16, Value) {
    // Review M2b (2g): Restore and Delete forever name the Bin copy by its binned time, as the
    // client does; the time is read from the board like the client's Bin view (none when the card
    // isn't in the Bin).
    let mut q = String::new();
    if what != "bin" {
        let got = send(app, ip, "GET", &format!("/api/files/{id}"), cookie, &[], vec![]).await;
        let board: Value = serde_json::from_slice(&got.bytes).unwrap_or(Value::Null);
        let at = board["bin"].as_array().into_iter().flatten().find(|c| c["uid"].as_u64() == Some(uid)).and_then(|c| c["binned"].as_str());
        if let Some(at) = at {
            q = format!("?binned={}", at.replace(':', "%3A"));
        }
    }
    let r = post(app, ip, &format!("/api/files/{id}/kanban/{uid}/{what}{q}"), cookie, json!({})).await;
    (r.status, r.json)
}

/// Card 148 step 2f through HTTP: an editor bins a card (server time, the editor, its column),
/// can't delete it forever (owner only) and can restore it (back in its column, Bin fields gone);
/// a second restore is told it isn't in the Bin; a viewer can't bin.
#[tokio::test]
async fn an_editor_bins_and_restores_a_card_but_only_the_owner_deletes_forever() {
    let (app, ip, ann, bob) = two().await;
    let board = json!({"columns": [{"name": "To do", "limit": null, "cards": [card(1, "a")]}, {"name": "Done", "limit": null, "cards": [card(2, "b")]}], "numbering": true, "last_number": 2});
    let id = upload(&app, &ip, &ann, "Ops.kanban", &board).await;
    let g = post(&app, &ip, &format!("/api/files/{id}/sharing"), &ann, json!({"people": {"bob": "edit"}})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);

    let (code, binned) = op(&app, &ip, &bob, &id, 2, "bin").await;
    assert_eq!(code, 200, "{binned:?}");
    let got = read(&app, &ip, &ann, &id).await;
    assert_eq!(got["columns"][1]["cards"], json!([]));
    let b = &got["bin"][0];
    assert_eq!((b["deleted_by"].as_str(), b["from"].as_str(), b["title"].as_str()), (Some("bob"), Some("Done"), Some("b")));
    assert_eq!(b["deleted_by_id"].as_str(), Some(auth::account_id(&app.store, "bob").as_str()));

    let (code, why) = op(&app, &ip, &bob, &id, 2, "forget").await;
    assert_eq!(code, 403, "{why:?}");
    assert_eq!(read(&app, &ip, &ann, &id).await, got, "a refused delete forever changes nothing");

    let (code, back) = op(&app, &ip, &bob, &id, 2, "restore").await;
    assert_eq!(code, 200, "{back:?}");
    let after = read(&app, &ip, &ann, &id).await;
    // Card 595: the server says who changed it last; nothing else is different.
    let mut want = card(2, "b");
    want["changed"] = after["columns"][1]["cards"][0]["changed"].clone();
    assert_eq!(want["changed"]["by"], "bob");
    assert_eq!(after["columns"][1]["cards"], json!([want]));
    assert!(after.get("bin").is_none(), "{after}");
    let (code, why) = op(&app, &ip, &bob, &id, 2, "restore").await;
    assert_eq!((code, why["error"].as_str()), (409, Some("That isn't in the Bin any more.")));

    let s = post(&app, &ip, &format!("/api/files/{id}/sharing"), &ann, json!({"people": {"bob": "view"}})).await;
    assert_eq!(s.status, 200, "{:?}", s.json);
    let (code, _) = op(&app, &ip, &bob, &id, 1, "bin").await;
    assert_eq!(code, 403, "a viewer can't bin");
    assert_eq!(read(&app, &ip, &ann, &id).await, after);

    // A stranger with no access gets the same 403 as for a missing file, and nothing changes.
    auth::add(&app.store, "cat", "Cat", "catpassword1").unwrap();
    let cat = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "cat", "password": "catpassword1"})).await);
    for what in ["bin", "restore", "forget"] {
        let (code, why) = op(&app, &ip, &cat, &id, 1, what).await;
        assert_eq!((code, why["error"].as_str()), (403, Some("You don't have access to that.")), "{what}");
    }
    assert_eq!(read(&app, &ip, &ann, &id).await, after);
}

/// Review L1 + L2 + L3 through HTTP: the owner deletes a card forever; a stale tab's save that
/// still has it in the Bin can't bring it back, and its new card with the old number gets a new
/// number; restoring a card whose column was removed puts it in the first column.
#[tokio::test]
async fn a_card_deleted_forever_stays_gone_and_its_number_is_never_reused() {
    let (app, ip, ann, _bob) = two().await;
    let board = json!({"columns": [{"name": "To do", "limit": null, "cards": [card(1, "a")]}, {"name": "Done", "limit": null, "cards": [card(2, "b"), card(4, "d")]}], "numbering": true, "last_number": 4});
    let id = upload(&app, &ip, &ann, "Numbers.kanban", &board).await;
    assert_eq!(op(&app, &ip, &ann, &id, 4, "bin").await.0, 200);
    assert_eq!(op(&app, &ip, &ann, &id, 4, "forget").await.0, 200);
    let (code, why) = op(&app, &ip, &ann, &id, 4, "restore").await;
    assert_eq!((code, why["error"].as_str()), (404, Some("That card was deleted for good.")));

    let mut new = card(77, "new");
    new["number"] = json!(4);
    let mut stale_bin = card(4, "d");
    stale_bin["binned"] = json!("2026-01-01T00:00:00Z");
    let stale = json!({"columns": [{"name": "To do", "limit": null, "cards": [card(1, "a"), new]}, {"name": "Done", "limit": null, "cards": [card(2, "b")]}], "numbering": true, "last_number": 3, "bin": [stale_bin]});
    assert!(save(&app, &ip, &ann, &id, &stale).await < 300);
    let got = read(&app, &ip, &ann, &id).await;
    assert!(got.get("bin").is_none_or(|b| b == &json!([])), "the card deleted forever is not back in the Bin: {got}");
    assert_eq!(got["columns"][0]["cards"][1]["number"], 5, "number 4 is never given again");
    assert_eq!(got["last_number"], 5);

    // L3: Done is removed after card 2 was binned; Restore puts it in the first column.
    assert_eq!(op(&app, &ip, &ann, &id, 2, "bin").await.0, 200);
    let mut one = read(&app, &ip, &ann, &id).await;
    one["columns"].as_array_mut().unwrap().truncate(1);
    assert!(save(&app, &ip, &ann, &id, &one).await < 300);
    assert_eq!(op(&app, &ip, &ann, &id, 2, "restore").await.0, 200);
    let last = read(&app, &ip, &ann, &id).await;
    assert_eq!(last["columns"][0]["cards"][2]["title"], "b");
    assert_eq!(last["columns"][0]["cards"][2]["number"], 2);
}

/// 30 days through the real store: the hourly pass deletes a card binned 31 days ago, but not on
/// the pass right after a clock jump (paused), and it records the card as gone.
#[tokio::test]
async fn the_hourly_pass_deletes_after_30_days_and_pauses_on_a_clock_jump() {
    let (app, ip, ann, _bob) = two().await;
    let board = json!({"columns": [{"name": "To do", "limit": null, "cards": [card(1, "a"), card(2, "b")]}]});
    let id = upload(&app, &ip, &ann, "Thirty.kanban", &board).await;
    assert_eq!(op(&app, &ip, &ann, &id, 2, "bin").await.0, 200);
    let now = store::now() as i64;
    assert_eq!(kanbanbin::purge_boards(&app.store, now + 3600), 0, "a fresh card stays");
    assert_eq!(kanbanbin::purge_boards(&app.store, now + 31 * 86400), 0, "the clock jumped: paused");
    assert_eq!(read(&app, &ip, &ann, &id).await["bin"].as_array().map(Vec::len), Some(1));
    assert_eq!(kanbanbin::purge_boards(&app.store, now + 31 * 86400 + 3600), 1);
    let got = read(&app, &ip, &ann, &id).await;
    assert!(got.get("bin").is_none(), "{got}");
    assert_eq!(got["gone"], json!(["u2"]));
    assert_eq!(got["columns"][0]["cards"], json!([card(1, "a")]));
}

/// Review M6 (2g), through the real route: an editor's save that leaves a card out puts it in the
/// Bin (bob, server time), never deletes it; the owner can still restore it by its id.
#[tokio::test]
async fn a_save_that_leaves_a_card_out_bins_it_through_the_route() {
    let (app, ip, ann, bob) = two().await;
    let card = |u: u64, t: &str| json!({"uid": u, "title": t, "description": "", "label": "", "due": "", "checklist": []});
    let board = json!({"columns": [{"name": "To do", "limit": null, "cards": [card(1, "Keep"), card(2, "Left out")]}]});
    let id = upload(&app, &ip, &ann, "Omit-plan.kanban", &board).await;
    let g = post(&app, &ip, &format!("/api/files/{id}/sharing"), &ann, json!({"people": {"bob": "edit"}})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let omit = json!({"columns": [{"name": "To do", "limit": null, "cards": [card(1, "Keep")]}]});
    assert!(save(&app, &ip, &bob, &id, &omit).await < 300);
    let got = read(&app, &ip, &ann, &id).await;
    assert_eq!(
        (got["bin"][0]["title"].as_str(), got["bin"][0]["deleted_by"].as_str(), got["bin"][0]["from"].as_str()),
        (Some("Left out"), Some("bob"), Some("To do")),
        "{got}"
    );
    // Review M2b (2g): a restore names the copy by its binned time.
    let r = post(&app, &ip, &format!("/api/files/{id}/kanban/2/restore"), &ann, json!({})).await;
    assert_eq!(r.status, 409, "no binned time = no copy picked: {:?}", r.json);
    let at = got["bin"][0]["binned"].as_str().unwrap().replace(':', "%3A");
    let r = post(&app, &ip, &format!("/api/files/{id}/kanban/2/restore?binned={at}"), &ann, json!({})).await;
    assert_eq!(r.status, 200, "{:?}", r.json);
    let got = read(&app, &ip, &ann, &id).await;
    assert_eq!(got["columns"][0]["cards"].as_array().map(Vec::len), Some(2), "{got}");
}

/// Review M1 + M2 (2g) through HTTP: a save holding two live cards with one id gets a 409 and
/// changes nothing; Delete forever naming a binned time no Bin copy has gets a 409 and deletes
/// nothing.
#[tokio::test]
async fn twin_ids_and_a_stale_forget_are_refused_through_the_route() {
    let (app, ip, ann, _bob) = two().await;
    let board = json!({"columns": [{"name": "A", "limit": null, "cards": [card(5, "e v2")]}], "bin": [{"uid": 6, "title": "x", "number": 6, "description": "", "label": "", "due": "", "checklist": [], "binned": "2026-12-09T12:00:00Z", "deleted_by": "ann", "deleted_by_id": "u1", "from": "A"}]});
    let id = upload(&app, &ip, &ann, "Twins.kanban", &board).await;
    let before = read(&app, &ip, &ann, &id).await;
    let twins = json!({"columns": [{"name": "A", "limit": null, "cards": [card(5, "e v2"), card(5, "e")]}], "bin": before["bin"].clone()});
    assert_eq!(save(&app, &ip, &ann, &id, &twins).await, 409);
    assert_eq!(read(&app, &ip, &ann, &id).await, before);
    let r = post(&app, &ip, &format!("/api/files/{id}/kanban/6/forget?binned=2026-01-01T00%3A00%3A00Z"), &ann, json!({})).await;
    assert_eq!((r.status, r.json["error"].as_str()), (409, Some("That card was deleted again since. Nothing has been changed.")));
    assert_eq!(read(&app, &ip, &ann, &id).await, before, "the stale forget deleted nothing");
}

/// Review M2b (2g), the reviewer's sequence through HTTP: tab B deletes X (its Bin row has no
/// server time); tab C restores X, edits it and deletes it again; tab B's Delete forever with no
/// binned time gets a 409 and C's edit stays in the Bin.
#[tokio::test]
async fn a_forget_without_a_binned_time_deletes_nothing_through_the_route() {
    let (app, ip, ann, _bob) = two().await;
    let col = |cards: Vec<Value>| json!({"columns": [{"name": "A", "limit": null, "cards": cards}]});
    let id = upload(&app, &ip, &ann, "Forget-stamp.kanban", &col(vec![card(5, "e v2")])).await;
    assert!(save(&app, &ip, &ann, &id, &col(vec![])).await < 300, "tab B deletes X");
    assert!(save(&app, &ip, &ann, &id, &col(vec![card(5, "e v3")])).await < 300, "tab C restores and edits X");
    assert!(save(&app, &ip, &ann, &id, &col(vec![])).await < 300, "tab C deletes X again");
    let before = read(&app, &ip, &ann, &id).await;
    assert!(before["bin"].as_array().into_iter().flatten().any(|c| c["title"] == "e v3"), "{before}");
    let r = post(&app, &ip, &format!("/api/files/{id}/kanban/5/forget"), &ann, json!({})).await;
    assert_eq!(r.status, 409, "a forget with no binned time must delete nothing: {:?}", r.json);
    assert_eq!(read(&app, &ip, &ann, &id).await, before, "C's edit is still in the Bin");
}

/// Review round 3 (2g), sequence (b) through the route: a legacy Bin row with no time (hand-edited
/// or from before stamps) is stamped by the first save, and the save's answer carries the stamps,
/// so the tab never reads the board back.
#[tokio::test]
async fn the_first_save_stamps_a_legacy_bin_row_and_answers_with_the_stamps() {
    let (app, ip, ann, _bob) = two().await;
    let board = json!({"columns": [{"name": "To do", "limit": null, "cards": [{"uid": 1, "title": "Keep", "description": "", "label": "", "due": "", "checklist": []}]}],
        "bin": [{"uid": 7, "title": "Legacy", "description": "", "label": "", "due": "", "checklist": []}]});
    let id = upload(&app, &ip, &ann, "Stamp-plan.kanban", &board).await;
    let edit = json!({"columns": [{"name": "To do", "limit": null, "cards": [{"uid": 1, "title": "Keep 2", "description": "", "label": "", "due": "", "checklist": []}]}]});
    let r = send(&app, &ip, "PUT", &format!("/api/files/{id}"), &ann, &[("if-match", "*")], serde_json::to_vec(&edit).unwrap()).await;
    assert_eq!(r.status, 200, "{:?}", r.json);
    let stored = read(&app, &ip, &ann, &id).await;
    let stamp = stored["bin"][0]["binned"].as_str().unwrap_or("");
    assert!(crate::notes::stamp_secs(stamp).is_some(), "the first save stamps the legacy Bin row: {stamp:?}");
    assert_eq!(r.json["stamps"]["bin"][0], json!({"uid": 7, "binned": stamp, "deleted_by": null}), "the save answer carries the stored stamp");
}

/// Card 148 step 2h, the stale tab's Empty bin through HTTP: the tab saw X in the Bin; Y was binned
/// since. Empty bin sends only X with the time the tab saw, so Y stays; and if X was restored and
/// deleted again meanwhile (a new time), the old time is refused (409) and X stays too.
#[tokio::test]
async fn a_stale_tabs_empty_bin_deletes_only_what_it_saw() {
    let (app, ip, ann, _bob) = two().await;
    let col = |cards: Vec<Value>| json!({"columns": [{"name": "A", "limit": null, "cards": cards}]});
    let id = upload(&app, &ip, &ann, "Empty-stale.kanban", &col(vec![card(5, "X"), card(6, "Y")])).await;
    assert!(save(&app, &ip, &ann, &id, &col(vec![card(6, "Y")])).await < 300, "X is deleted");
    let seen = read(&app, &ip, &ann, &id).await;
    let x_at = seen["bin"][0]["binned"].as_str().unwrap().replace(':', "%3A");
    assert!(save(&app, &ip, &ann, &id, &col(vec![])).await < 300, "Y is deleted after the tab last read");
    let r = post(&app, &ip, &format!("/api/files/{id}/kanban/5/forget?binned={x_at}"), &ann, json!({})).await;
    assert_eq!(r.status, 200, "{:?}", r.json);
    let now = read(&app, &ip, &ann, &id).await;
    let titles: Vec<&str> = now["bin"].as_array().unwrap().iter().filter_map(|c| c["title"].as_str()).collect();
    assert_eq!(titles, vec!["Y"], "Y was binned after the tab's last read and stays: {now}");
    let r = post(&app, &ip, &format!("/api/files/{id}/kanban/6/forget?binned=2020-01-01T00%3A00%3A00Z"), &ann, json!({})).await;
    assert_eq!(r.status, 409, "an old time deletes nothing");
    assert_eq!(read(&app, &ip, &ann, &id).await, now);
}
