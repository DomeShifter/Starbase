//! Card 692: a folder that is lost with the container is said at the start and in Settings, and is
//! refused for the backups. How each kind of folder is told apart: mounts_tests.rs.

use std::path::{Path, PathBuf};

use serde_json::json;

use super::*;
use crate::mounts::{fake_container, fake_mount_of};
use crate::tests::{owned, post, send};

const NO_NAME: &str = "/var/lib/docker/volumes/0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef/_data";

/// A folder in a pretended container, with `source` of the machine's disk connected there.
fn connected(source: &str, fstype: &str) -> PathBuf {
    let dir = std::fs::canonicalize(crate::testapp::temp_folder("c692")).unwrap();
    fake_container(&dir);
    fake_mount_of(&dir, "8:1", source, fstype);
    dir
}

fn said_at_the_start(base: &Path) -> Vec<String> {
    let mut said = Vec::new();
    crate::start_check::check(base, true, &mut said).expect("it starts all the same");
    said
}

#[test]
fn the_log_says_at_the_start_that_the_data_folder_wont_last() {
    let base = connected(NO_NAME, "ext4");
    let said = said_at_the_start(&base);
    assert_eq!(said.len(), 1, "{said:?}");
    let place = base.display().to_string();
    for part in [place.as_str(), "won't last", "volume without a name", "Copy it", "A folder that won't last"] {
        assert!(said[0].contains(part), "{part}: {}", said[0]);
    }
    let memory = said_at_the_start(&connected("/", "tmpfs"));
    assert!(memory.len() == 1 && memory[0].contains("memory"), "{memory:?}");
}

#[test]
fn the_log_says_nothing_about_a_folder_that_lasts() {
    for source in ["/home/ann/starbase/data", "/var/lib/docker/volumes/starbase/_data"] {
        assert_eq!(said_at_the_start(&connected(source, "ext4")), Vec::<String>::new(), "{source}");
    }
}

/// The files on a disk of their own inside a data folder that nobody connected: the settings and the
/// key of the backups are in the data folder.
#[test]
fn a_data_folder_that_wont_last_is_said_also_when_the_files_in_it_do() {
    let base = connected(NO_NAME, "ext4");
    let root = base.join("nas");
    std::fs::create_dir(&root).unwrap();
    fake_mount_of(&root, "8:2", "/tank/files", "ext4");
    assert!(data_folder(&base, &root).is_some_and(|s| s.contains(&format!("folder {} ", base.display()))));
    let kept = connected("/srv/starbase", "ext4");
    let lost = kept.join("ram");
    std::fs::create_dir(&lost).unwrap();
    fake_mount_of(&lost, "0:50", "/", "tmpfs");
    assert_eq!(data_folder(&kept, &kept), None);
    assert!(data_folder(&kept, &lost).is_some_and(|s| s.contains(&lost.display().to_string())));
}

#[tokio::test]
async fn backups_into_a_folder_that_wont_last_are_refused_and_nothing_is_kept() {
    let (app, ip, boss) = owned().await;
    let lost = connected(NO_NAME, "ext4");
    // Also a folder still to be made in it.
    for to in [lost.clone(), lost.join("new")] {
        let body = json!({"to": to.to_str().unwrap(), "on": true, "hour": 3});
        let r = post(&app, &ip, "/api/backup", &boss, body).await;
        assert_eq!(r.status, 400, "{}", r.json);
        let why = r.json["error"].as_str().unwrap_or_default();
        assert!(why.contains("volume without a name") && why.contains("Connect a folder"), "{why}");
        assert!(!why.contains("First"), "the data folder lasts: {why}");
    }
    assert!(!lost.join("new").exists() && std::fs::read_dir(&lost).unwrap().next().is_none(), "nothing was written there");
    let now = send(&app, &ip, "GET", "/api/backup", &boss, &[], vec![]).await.json;
    assert_eq!((&now["set_up"], &now["wont_last"]), (&json!(false), &json!(null)));

    let kept = connected("/mnt/backup-disk/starbase", "ext4");
    let r = post(&app, &ip, "/api/backup", &boss, json!({"to": kept.to_str().unwrap(), "on": false, "hour": 3})).await;
    assert_eq!(r.status, 200, "control: a connected folder: {}", r.json);
}

/// What counts is where the files really are.
#[test]
fn a_link_is_followed_to_the_folder_it_leads_to() {
    let (lost, kept) = (connected(NO_NAME, "ext4"), connected("/srv/starbase", "ext4"));
    std::os::unix::fs::symlink(&lost, kept.join("away")).unwrap();
    std::os::unix::fs::symlink(&kept, lost.join("home")).unwrap();
    assert_eq!(fleeting(&kept.join("away")), Some(Fleeting::Unnamed));
    assert_eq!(fleeting(&kept.join("away/new")), Some(Fleeting::Unnamed));
    assert_eq!(fleeting(&lost.join("home")), None);
}

/// Chosen before this was refused: no backups at all would be worse.
#[tokio::test]
async fn a_backup_folder_in_use_goes_on_and_settings_says_it() {
    let (app, ip, boss) = owned().await;
    let to = connected("/mnt/backup-disk/starbase", "ext4");
    let save = |hour: u8| json!({"to": to.to_str().unwrap(), "on": false, "hour": hour});
    assert_eq!(post(&app, &ip, "/api/backup", &boss, save(3)).await.status, 200);
    fake_mount_of(&to, "8:1", NO_NAME, "ext4");
    let r = post(&app, &ip, "/api/backup", &boss, save(5)).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let now = send(&app, &ip, "GET", "/api/backup", &boss, &[], vec![]).await.json;
    assert_eq!(now["hour"], json!(5));
    assert!(now["wont_last"].as_str().is_some_and(|s| s.contains("volume without a name")), "{now}");
}

/// Making the container again for the backups would lose the files: that comes first.
#[test]
fn a_refusal_says_first_what_to_do_about_the_data_folder() {
    let (base, to) = (connected(NO_NAME, "ext4"), connected(NO_NAME, "ext4"));
    let why = refuse(to.to_str().unwrap(), &base, &base).unwrap_err();
    assert!(why.contains(&format!("First copy {}", base.display())), "{why}");
}

#[tokio::test]
async fn settings_says_that_the_data_folder_wont_last() {
    let (app, ip, boss) = owned().await;
    let get = async || send(&app, &ip, "GET", "/api/storage", &boss, &[], vec![]).await;
    let before = get().await;
    assert_eq!((before.status, &before.json["wont_last"]), (200, &json!(null)), "control");
    let base = std::fs::canonicalize(&app.base).unwrap();
    fake_container(&base);
    fake_mount_of(&base, "8:1", NO_NAME, "ext4");
    let after = get().await;
    assert!(after.json["wont_last"].as_str().is_some_and(|s| s.contains("won't last")), "{}", after.json);
}
