//! Card 680: what "Save my text as a copy" in Notes needs from the server, through the real HTTP router: one press or ten
//! make one notebook of the caller's own, and words for a note that is in the copy's Bin get in as a new note.

use super::notes_bin_items_tests::{notebook, open, save, two};
use super::tests::{post, send};
use super::*;
use starbase_design::note_copy::{Sent, still_to_send};

async fn book(app: &Shared, ip: &str, id: &str, c: &str) -> Value {
    serde_json::from_slice(&open(app, ip, id, c).await.bytes).unwrap()
}

fn note(id: &str, text: &str, state: &str) -> Value {
    json!({ "id": id, "title": "", "text": text, "state": state })
}

#[tokio::test]
async fn notes_copy_the_same_request_makes_one_notebook_of_the_callers_own() {
    let (app, ip, ann, bob) = two().await;
    let old = notebook(&app, &ip, &ann, "Work").await;
    assert_eq!(
        send(&app, &ip, "PUT", &format!("/api/notes/{old}/share"), &ann, &[], json!({"people": {"bob": "edit"}}).to_string().into_bytes())
            .await
            .status,
        200
    );
    let ask = json!({ "name": "Work (conflicted copy)", "request": "t1" });
    let first = post(&app, &ip, "/api/notes", &bob, ask.clone()).await.json;
    let again = post(&app, &ip, "/api/notes", &bob, ask).await.json;
    assert_eq!((&first["id"], &first["name"]), (&again["id"], &json!("Work (conflicted copy)")));
    let rows = send(&app, &ip, "GET", "/api/notes", &bob, &[], vec![]).await.json["rows"].as_array().unwrap().clone();
    let mine: Vec<&Value> = rows.iter().filter(|r| r["role"] == "owner" && r["id"] == first["id"]).collect();
    assert_eq!((mine.len(), &mine[0]["shared_with"]), (1, &json!(0)), "{rows:?}");
    assert_eq!(open(&app, &ip, first["id"].as_str().unwrap(), &ann).await.status, 404, "the other person can't open it");
}

#[tokio::test]
async fn notes_copy_words_for_a_note_in_the_copys_bin_get_in() {
    let (app, ip, ann, _bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Copy").await;
    let (mut sent, mut count): (Vec<Sent>, usize) = (vec![], 0);
    // Each round: what the page has now, and what the copy must show outside its Bin.
    for (mine, shown) in [
        (vec![note("a", "one", "active"), note("b", "one", "active")], vec!["one", "one"]),
        (vec![note("a", "one two", "binned"), note("b", "one", "active")], vec!["one"]),
        (vec![note("a", "one two three", "active"), note("b", "one", "active")], vec!["one", "one two three"]),
        (vec![note("a", "one two three four", "active"), note("b", "one", "active")], vec!["one", "one two three four"]),
    ] {
        let mut copy = book(&app, &ip, &id, &ann).await;
        let notes = copy["notes"].as_array().unwrap().clone();
        let next = still_to_send(&mine, &notes, &sent, || {
            count += 1;
            format!("new{count}")
        })
        .expect("something to send");
        sent.extend(next.sent);
        copy["notes"] = json!(next.notes);
        save(&app, &ip, &id, &ann, &copy.to_string()).await;
        let after = book(&app, &ip, &id, &ann).await["notes"].as_array().unwrap().clone();
        assert_eq!(still_to_send(&mine, &after, &sent, || unreachable!()), None, "a read shows all of it: {after:?}");
        let mut out: Vec<&str> = after.iter().filter(|n| n["state"] != "binned").map(|n| n["text"].as_str().unwrap()).collect();
        out.sort_unstable();
        assert_eq!(out, shown);
    }
}
