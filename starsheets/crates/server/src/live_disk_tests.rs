use super::*;

/// What came through Starbase is whole at once; what another program writes gets a second look, and a file that can't
/// be read, or changes all the time, some patience.
#[test]
fn how_long_a_file_that_does_not_open_is_waited_for() {
    let start = Instant::now();
    let look = |version: Option<&str>, seen: Duration, how: How, after: Duration| {
        let version = version.map(str::to_string);
        Unread { version, seen: start + seen, since: start, told: None, joined: Vec::new() }.sure(how, start + after)
    };
    let none = Duration::ZERO;
    for how in [How::Uploaded, How::Restored, How::Saved] {
        assert!(look(Some("a"), none, how, none), "{how:?}");
        assert!(!look(None, none, how, DISK_CHECK * 2), "{how:?}: an error in reading says nothing about the file");
    }
    assert!(!look(Some("a"), none, How::Outside, none));
    assert!(look(Some("a"), none, How::Outside, DISK_CHECK));
    assert!(!look(Some("b"), DISK_CHECK * 2, How::Outside, DISK_CHECK * 2), "still being written");
    assert!(look(Some("b"), PATIENCE, How::Outside, PATIENCE), "it never ends");
    assert!(!look(None, none, How::Outside, PATIENCE - DISK_CHECK));
    assert!(look(None, none, How::Outside, PATIENCE));
}
