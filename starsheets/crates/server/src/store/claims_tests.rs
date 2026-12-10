//! Card 277: a stop between "reserve the name" and "the real file lands" leaves no empty file
//! or folder behind after a restart, and nothing a person made (empty or not) is ever removed.

use super::*;

fn store() -> Store {
    let dir = std::env::temp_dir().join(format!("starsheets-claims-{}", random_hex(6)));
    fs::create_dir_all(dir.join("f")).unwrap();
    let s = Store { root: dir, keep: 2, spaces: false };
    fs::create_dir_all(s.meta()).unwrap();
    s
}

/// A claim the server "stopped" right after: its placeholder is on disk, the real file never came.
fn stopped_claim(s: &Store, stem: &str, ext: &str) -> String {
    let _scope = claims::Scope::enter();
    claims::stop_after_next_claim(s);
    assert!(s.reserve_name("f", stem, ext, None).is_err(), "the simulated stop ends the claim");
    let p = s.full(&join("f", &format!("{stem}{ext}")));
    assert!(p.is_file() && fs::metadata(&p).unwrap().len() == 0, "the empty placeholder is there before the restart");
    join("f", &format!("{stem}{ext}"))
}

#[test]
fn card277_a_stop_after_the_claim_leaves_no_empty_file_but_a_persons_own_empty_things_stay() {
    let s = store();
    // A person's own empty file and folder, with names like the claim's.
    fs::write(s.full("f/Report (2).txt"), b"").unwrap();
    fs::write(s.full("f/Report copy.txt"), b"").unwrap();
    fs::create_dir(s.full("f/New folder (2)")).unwrap();
    let left = stopped_claim(&s, "Report", ".txt");
    s.claims_as_if_restarted();
    assert_eq!(s.sweep_claims(), 1, "the one placeholder goes");
    assert!(!s.full(&left).exists(), "no empty leftover after the restart");
    assert!(s.full("f/Report (2).txt").is_file() && s.full("f/Report copy.txt").is_file(), "a person's own empty files stay");
    assert!(s.full("f/New folder (2)").is_dir(), "a person's own empty folder stays");
    assert_eq!(s.claims_waiting(), 0, "the journal is empty again");
}

#[test]
fn card277_a_placeholder_the_real_file_reached_is_never_removed_even_when_that_file_is_empty() {
    let s = store();
    let renamed_onto = stopped_claim(&s, "Moved", ".txt");
    let written_into = stopped_claim(&s, "Copied", ".txt");
    let truncated = stopped_claim(&s, "Saved", ".txt");
    // The real files landed before the stop: an empty file renamed onto the name (new inode),
    // bytes written into it, and an empty save (open with truncate) onto it.
    fs::write(s.full("f/.incoming"), b"").unwrap();
    fs::rename(s.full("f/.incoming"), s.full(&renamed_onto)).unwrap();
    fs::write(s.full(&written_into), b"real bytes").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    fs::write(s.full(&truncated), b"").unwrap();
    s.claims_as_if_restarted();
    assert_eq!(s.sweep_claims(), 0, "nothing that may be real is removed");
    for p in [&renamed_onto, &written_into, &truncated] {
        assert!(s.full(p).is_file(), "{p} stays");
    }
    assert_eq!(fs::read(s.full(&written_into)).unwrap(), b"real bytes");
    assert_eq!(s.claims_waiting(), 0);
}

#[test]
fn card277_a_finished_claim_leaves_no_journal_entry_and_this_runs_entries_are_never_swept() {
    let s = store();
    {
        let _scope = claims::Scope::enter();
        let name = s.reserve_name("f", "Done", ".txt", None).unwrap();
        assert_eq!(s.claims_waiting(), 1, "journaled while the request runs");
        // This run's own entry is in use: a sweep now leaves it and its placeholder alone.
        assert_eq!(s.sweep_claims(), 0);
        assert!(s.full(&join("f", &name)).is_file());
    }
    assert_eq!(s.claims_waiting(), 0, "the request ended: its entry went");
    s.claims_as_if_restarted();
    assert_eq!(s.sweep_claims(), 0);
    assert!(s.full("f/Done.txt").is_file(), "an empty file a finished request made is the person's");
}

#[test]
fn card277_an_entry_without_proof_or_with_an_odd_path_removes_nothing() {
    let s = store();
    fs::write(s.full("f/Mine.txt"), b"").unwrap();
    let dir = s.meta().join("claims");
    fs::create_dir_all(&dir).unwrap();
    let m = fs::symlink_metadata(s.full("f/Mine.txt")).unwrap();
    use std::os::unix::fs::MetadataExt;
    // A stop between the two journal writes: the path, no proof.
    fs::write(dir.join("earlier-a.json"), serde_json::to_vec(&json!({"path": "f/Mine.txt"})).unwrap()).unwrap();
    // Proof for another inode, and a path that climbs out.
    fs::write(dir.join("earlier-b.json"), serde_json::to_vec(&json!({"path": "f/Mine.txt", "proof": {"ino": m.ino() + 1}})).unwrap()).unwrap();
    fs::write(dir.join("earlier-c.json"), serde_json::to_vec(&json!({"path": "f/../f/Mine.txt", "proof": {}})).unwrap()).unwrap();
    fs::write(dir.join("earlier-d.tmp"), b"{").unwrap();
    assert_eq!(s.sweep_claims(), 0);
    assert!(s.full("f/Mine.txt").is_file());
    assert_eq!(s.claims_waiting(), 0);
}

/// Through the HTTP routes: a move stopped right after its claim leaves nothing after a restart.
#[tokio::test]
async fn card277_through_the_routes_a_stopped_move_leaves_nothing_after_a_restart() {
    use crate::tests::{owned, send};
    let (app, ip, boss) = owned().await;
    let plan = send(&app, &ip, "POST", "/api/files?name=Plan.txt&as_is=1&folder=boss", &boss, &[], b"plan".to_vec()).await;
    assert!(plan.status < 300, "{}", plan.json);
    let plan = plan.json["id"].as_str().unwrap().to_string();
    let empty = send(&app, &ip, "POST", "/api/files?name=Empty.txt&as_is=1&folder=boss", &boss, &[], vec![]).await;
    assert!(empty.status < 300, "a person's own empty file: {}", empty.json);
    for name in ["Into", "Dest copy"] {
        let g = send(&app, &ip, "POST", &format!("/api/folders?path=boss&name={}", name.replace(' ', "%20")), &boss, &[], vec![]).await;
        assert!(g.status < 300, "{}", g.json);
    }
    let st = &app.store;
    assert!(st.full("boss/Plan.txt").is_file() && st.full("boss/Empty.txt").is_file() && st.full("boss/Dest copy").is_dir());

    claims::stop_after_next_claim(st);
    let g = send(&app, &ip, "POST", &format!("/api/files/{plan}/move?folder=boss%2FInto"), &boss, &[], vec![]).await;
    assert!(g.status >= 300, "the stop came before the move");
    assert_eq!(fs::metadata(st.full("boss/Into/Plan.txt")).unwrap().len(), 0, "the empty file placeholder is there");
    assert_eq!(fs::read(st.full("boss/Plan.txt")).unwrap(), b"plan", "the original is kept");

    st.claims_as_if_restarted();
    assert_eq!(st.sweep_claims(), 1);
    assert!(!st.full("boss/Into/Plan.txt").exists(), "no leftovers");
    assert!(st.full("boss/Into").is_dir() && st.full("boss/Dest copy").is_dir(), "a person's own empty folders stay");
    assert_eq!(fs::read(st.full("boss/Empty.txt")).unwrap(), b"", "a person's own empty file stays");
    assert_eq!(fs::read(st.full("boss/Plan.txt")).unwrap(), b"plan");
    let g = send(&app, &ip, "POST", &format!("/api/files/{plan}/move?folder=boss%2FInto"), &boss, &[], vec![]).await;
    assert_eq!((g.status, g.json["name"].as_str()), (200, Some("Plan.txt")), "the move works again, under its own name: {}", g.json);
}

/// Review M1: a route whose placeholder IS the final object (a new folder, a same-disk copy of
/// an empty file) must leave no journal entry. Even when every entry removal fails (or is lost
/// in a power cut), a restart's sweep keeps the person's new empty folder and empty copy.
#[tokio::test]
async fn card277_final_objects_survive_a_lost_entry_removal_and_a_restart() {
    use crate::tests::{owned, send};
    let (app, ip, boss) = owned().await;
    let st = &app.store;
    let empty = send(&app, &ip, "POST", "/api/files?name=Empty.txt&as_is=1&folder=boss", &boss, &[], vec![]).await;
    assert!(empty.status < 300, "{}", empty.json);
    let empty = empty.json["id"].as_str().unwrap().to_string();
    claims::lose_entry_removals(st);
    let g = send(&app, &ip, "POST", "/api/folders?path=boss&name=Brand%20new", &boss, &[], vec![]).await;
    assert_eq!(g.status, 201, "{}", g.json);
    let c = send(&app, &ip, "POST", &format!("/api/files/{empty}/copy"), &boss, &[], vec![]).await;
    assert!(c.status < 300, "{}", c.json);
    assert!(st.full("boss/Copy of Empty.txt").is_file());
    st.claims_as_if_restarted();
    st.sweep_claims();
    assert!(st.full("boss/Brand new").is_dir(), "the person's new empty folder survives a restart");
    assert!(st.full("boss/Copy of Empty.txt").is_file(), "the person's empty copy survives a restart");
}
