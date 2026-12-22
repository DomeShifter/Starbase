//! Card 407 part 3 (James, 22 Dec): a restore from a backup leaves out every shared drive the
//! person is not in, says how many and names none; a drive's own Manager can bring that drive back.

use super::*;

async fn restore(w: &World, who: &str, body: Value) -> Got {
    w.ask("POST", "/api/backup/restore", who, serde_json::to_vec(&body).unwrap()).await
}

/// Everything below `rel`, as paths in it.
fn below(w: &World, rel: &str) -> Vec<String> {
    let (files, folders) = w.app.store.walk_below(rel, 10_000).unwrap();
    files.into_iter().chain(folders).map(|p| p[rel.len() + 1..].to_string()).collect()
}

fn restored(r: &Got) -> &str {
    assert_eq!(r.status, 200, "{}", r.json);
    r.json["folder"].as_str().unwrap()
}

#[tokio::test]
async fn an_owner_restores_only_the_drives_they_are_in() {
    let w = world().await;
    let copy = format!("Elsewhere/{}", w.plans());
    for dir in [copy.as_str(), "Elsewhere/ann/Box", "ann/+202612"] {
        std::fs::create_dir_all(w.app.store.full(dir)).unwrap();
        std::fs::write(w.app.store.full(dir).join("Copied.csv"), b"a\n").unwrap();
    }
    let id = backed_up(&w, vec![format!("{}/Inside.csv", w.plans())]).await;
    crate::backup::update(&w.app.base, |s| {
        s.remove("damaged");
    })
    .unwrap();
    let everyone = json!({"id": id, "whose": ""});
    let of_drive = json!({"id": id, "whose": format!("+{}", w.drive)});
    let inside = format!("{}/Inside.csv", w.plans());

    owner_in(&w, Some("viewer")).await;
    let r = restore(&w, &w.boss, everyone.clone()).await;
    let got = below(&w, restored(&r));
    assert!(got.contains(&inside) && got.contains(&format!("{copy}/Copied.csv")), "control: in the drive: {got:?}");
    assert_eq!(r.json["drives_left_out"], json!(0), "{}", r.json);

    owner_in(&w, None).await;
    let r = restore(&w, &w.boss, everyone).await;
    w.quiet(&r, "a restore of everyone's files");
    let got = below(&w, restored(&r));
    assert!(w.named(&got.join("\n")).is_none(), "nothing of the drive is on the disk: {got:?}");
    for kept in ["ann/Box/Beach.csv", "ann/+202612/Copied.csv", "Elsewhere/ann/Box/Copied.csv"] {
        assert!(got.contains(&kept.to_string()), "{kept} came back: {got:?}");
    }
    assert_eq!((&r.json["drives_left_out"], &r.json["skipped_count"]), (&json!(1), &json!(0)), "one drive, twice in the backup: {}", r.json);
    // One folder of the backup that holds a copy of the drive.
    let r = restore(&w, &w.boss, json!({"id": id, "whose": "Elsewhere"})).await;
    assert_eq!(r.json["drives_left_out"], json!(1), "{}", r.json);
    let got = below(&w, restored(&r));
    assert!(w.named(&got.join("\n")).is_none() && got.contains(&"ann/Box/Copied.csv".to_string()), "{got:?}");

    // The drive by its id: the answer of a drive that never was, and nothing is written.
    let before = below(&w, &format!("+{}", w.drive));
    let r = restore(&w, &w.boss, of_drive.clone()).await;
    let never = restore(&w, &w.boss, json!({"id": id, "whose": "+0123456789ab"})).await;
    assert_eq!((r.status, &r.bytes), (404, &never.bytes), "{}", r.json);
    let said = "That shared drive isn't available to you. Ask one of its Managers to add you, then restore again.";
    assert_eq!(r.json["error"], json!(said), "what to do instead, and no name");
    // In the drive but not its Manager: may read it, may not write a copy into it.
    for role in ["viewer", "editor"] {
        owner_in(&w, Some(role)).await;
        let r = restore(&w, &w.boss, of_drive.clone()).await;
        assert_eq!(r.status, 403, "{role}: {}", r.json);
        assert!(r.json["error"].as_str().unwrap().contains("Choose \"Everyone's files\""), "{role}: {}", r.json);
        assert!(!boss_gets(&w, "/api/backup/people").await.json.to_string().contains(&w.drive), "{role}: not offered");
    }
    assert_eq!(below(&w, &format!("+{}", w.drive)), before);

    owner_in(&w, Some("manager")).await;
    let people = boss_gets(&w, "/api/backup/people").await.json;
    let row = people.as_array().unwrap().iter().find(|p| p["name"] == of_drive["whose"]).unwrap_or_else(|| panic!("{people}"));
    assert_eq!(row["drive"], json!("Team"), "offered by the drive's own name");
    let r = restore(&w, &w.boss, of_drive).await;
    let at = restored(&r);
    assert!(at.starts_with(&format!("+{}/Restored from backup ", w.drive)), "{at}");
    assert!(below(&w, at).contains(&format!("{SECRET}/Inside.csv")), "it comes back beside what is there now");
}

/// Someone who is not the server's owner: a Manager may list when backups were made and bring back
/// their own drive, nothing else; nobody else gets anything.
#[tokio::test]
async fn a_drives_own_manager_restores_that_drive_and_nothing_else() {
    let w = world().await;
    let id = backed_up(&w, vec!["ann/Box/Beach.csv".to_string()]).await;
    let of_drive = json!({"id": id, "whose": format!("+{}", w.drive)});
    std::fs::remove_file(w.app.store.full(&format!("{}/Inside.csv", w.plans()))).unwrap();

    for (name, who) in [("bob", &w.bob), ("cy", &w.cy), ("eve", &w.eve)] {
        let r = restore(&w, who, of_drive.clone()).await;
        assert_eq!(r.status, 403, "{name}: {}", r.json);
        assert_eq!(w.ask("GET", "/api/backup/list", who, vec![]).await.status, 403, "{name}");
    }
    let r = w.ask("GET", "/api/backup/list", &w.ann, vec![]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let keys: Vec<&String> = r.json[0].as_object().unwrap().keys().collect();
    assert_eq!(keys, ["id", "label", "time"], "when, and nothing about other people's files");
    for body in [
        json!({"id": id}),
        json!({"id": id, "whose": ""}),
        json!({"id": id, "whose": "ann"}),
        json!({"id": id, "whose": w.boss_is}),
        json!({"id": id, "whose": "+0123456789ab"}),
    ] {
        let r = restore(&w, &w.ann, body.clone()).await;
        assert_eq!(r.status, 403, "{body}: {}", r.json);
    }
    // Everything else about backups, also when the request names the drive they manage: that opens
    // the restore of that drive and nothing more.
    let one = format!("/{id}");
    for (method, what) in [
        ("GET", ""),
        ("GET", "/key"),
        ("GET", "/people"),
        ("POST", ""),
        ("POST", "/run"),
        ("POST", "/fresh"),
        ("POST", "/folder"),
        ("POST", "/frees"),
        ("DELETE", one.as_str()),
    ] {
        for body in [json!({}), of_drive.clone()] {
            let r = w.ask(method, &format!("/api/backup{what}"), &w.ann, serde_json::to_vec(&body).unwrap()).await;
            assert_eq!(r.status, 403, "{method} {what} {body}: {}", r.json);
        }
    }
    let r = restore(&w, &w.ann, of_drive.clone()).await;
    let at = restored(&r);
    assert!(at.starts_with(&format!("+{}/Restored from backup ", w.drive)), "{at}");
    assert!(below(&w, at).contains(&format!("{SECRET}/Inside.csv")), "the file that was lost is back");
    // No longer its Manager: refused again.
    w.members(json!([["ann", "manager"], ["eve", "manager"]])).await;
    assert_eq!(restore(&w, &w.eve, of_drive.clone()).await.status, 200, "control: eve manages it now");
    w.members(json!([["ann", "manager"], ["eve", "editor"]])).await;
    assert_eq!(restore(&w, &w.eve, of_drive).await.status, 403);
}

/// The Managers' accounts are gone: the drive goes on to who is left, in the end to the server's
/// owner (card 303, Q1), and with it the right to restore it. A drive whose record can't be read is
/// nobody's: left out.
#[tokio::test]
async fn a_drive_nobody_is_left_in_can_be_restored_by_the_servers_owner() {
    let w = world().await;
    let id = backed_up(&w, vec![]).await;
    let of_drive = json!({"id": id, "whose": format!("+{}", w.drive)});
    w.members(json!([["ann", "manager"]])).await;
    assert_eq!(restore(&w, &w.boss, of_drive.clone()).await.status, 404, "control: while ann has it");
    crate::drives::retire_name(&w.app.store, "ann").unwrap();
    let r = restore(&w, &w.boss, of_drive.clone()).await;
    assert!(below(&w, restored(&r)).contains(&format!("{SECRET}/Inside.csv")));
    std::fs::write(w.app.store.full(&format!("+{}/.drive.json", w.drive)), b"{").unwrap();
    assert_eq!(restore(&w, &w.boss, of_drive).await.status, 404, "its record can't be read");
    let r = restore(&w, &w.boss, json!({"id": id, "whose": ""})).await;
    assert!(w.named(&below(&w, restored(&r)).join("\n")).is_none());
    assert_eq!(r.json["drives_left_out"], json!(1), "{}", r.json);
}
