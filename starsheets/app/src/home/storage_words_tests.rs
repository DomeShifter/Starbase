//! Card 693: a storage size the server could not read is said to be not known, never "0 B".

use serde_json::json;

use super::View;
use super::driver::{Driver, FakeServer};
use crate::store::Method;

fn drive(usage: serde_json::Value) -> Driver {
    let s = FakeServer::new();
    s.on(Method::Get, "api/files", json!({"space": "ada", "files": [], "folders": ["ada/X"]}));
    s.on(Method::Get, "api/usage", usage);
    let mut d = Driver::drive(&s);
    d.home_mut().navigate(View::Storage);
    d.frames(4);
    d
}

#[test]
fn a_size_the_server_could_not_read_is_not_shown_as_zero() {
    let d = drive(json!({"used": null, "files": null, "bin": null, "free": 1000, "total": 4000}));
    assert_eq!(d.home().storage_words().as_deref(), Some("Used space not known"));
    d.expect_text("How much your files use is not known right now. How much the bin holds is not known right now.");
    d.expect_no_text("0 B");
}

#[test]
fn known_sizes_are_shown_as_before_and_one_unknown_leaves_the_other() {
    let d = drive(json!({"used": 0, "files": 0, "bin": 12, "free": 1000, "total": 4000}));
    assert_eq!(d.home().storage_words().as_deref(), Some("0 B used of 3.9 KB"));
    d.expect_text("0 B used by your files, biggest first. The bin holds 12 B more.");
    let d = drive(json!({"used": 7, "files": 1, "bin": null, "free": 1000, "total": 4000}));
    d.expect_text("7 B used by your files, biggest first. How much the bin holds is not known right now.");
}
