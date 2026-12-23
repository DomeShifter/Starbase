//! Card 508: when Photos can't make or write its cache folder, the owner is told so and who must
//! own the folder; everyone else keeps the short sentence.

use super::tests::tmp;
use super::{Config, Photos, not_set_up_for};
use crate::auth::User;
use crate::store::Store;

fn user(name: &str, owner: bool) -> User {
    User { username: name.into(), name: name.into(), colour: "#123456".into(), owner }
}

#[test]
fn an_unwritable_cache_folder_is_told_to_the_owner_only() {
    let s = Store { root: tmp("cache-fault"), keep: 3, spaces: true };
    // A cache "folder" below a plain file can never be made (not-a-directory), root or not.
    let file = s.root.join("in-the-way");
    std::fs::write(&file, b"x").unwrap();
    let cfg = Config {
        workers: 1,
        child_memory: super::decode::CHILD_MEMORY,
        rescan: None,
        cache: Some(file.join("sub")),
        cache_cap: 1 << 30,
        watch: false,
    };
    let short = super::not_set_up().to_string();
    let (ada, bob) = (user("ada", true), user("bob", false));
    // before anything failed: everybody gets the short sentence (a positive control)
    assert_eq!(not_set_up_for(&s, true, Some(&ada)), short);
    assert!(Photos::start(&s, cfg).is_err());
    let told = not_set_up_for(&s, true, Some(&ada));
    assert!(told.contains("can't write its cache folder") && told.contains("must be owned by the user the server runs as"), "{told}");
    assert!(told.contains("in-the-way"), "names the folder: {told}");
    assert_eq!(not_set_up_for(&s, true, Some(&bob)), short, "a non-owner");
    assert_eq!(not_set_up_for(&s, true, None), short, "signed out");
    assert_eq!(not_set_up_for(&s, false, None), told, "accounts off: the person is the owner");
    assert_eq!(super::admin_unavailable_for(&s), told, "the owner-only status page");
    // another store is not told about this one
    let other = Store { root: tmp("cache-fault-other"), keep: 3, spaces: true };
    assert_eq!(not_set_up_for(&other, true, Some(&ada)), short);
    // fixed: the next start clears it
    let ok = Config {
        workers: 1,
        child_memory: super::decode::CHILD_MEMORY,
        rescan: None,
        cache: Some(s.root.join("cache-ok")),
        cache_cap: 1 << 30,
        watch: false,
    };
    Photos::start(&s, ok).unwrap();
    assert_eq!(not_set_up_for(&s, true, Some(&ada)), short);
}
