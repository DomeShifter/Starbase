//! Card 495: a program outside Starbase writes a file while the server reads it. The page must never get
//! old bytes under the new version: its next save would go over the other program's words.

use std::cell::Cell;

use super::*;

/// A file that is written again right after each of the first `writes` looks at it.
fn file(writes: usize) -> (Cell<usize>, impl Fn(&Cell<usize>) -> usize) {
    (Cell::new(0), move |looks: &Cell<usize>| {
        let n = looks.get();
        looks.set(n + 1);
        n.min(writes)
    })
}

#[test]
fn s495_old_bytes_never_get_the_new_version() {
    for writes in 0..12 {
        let (looks, look) = file(writes);
        let version = || Ok(format!("v{}", look(&looks)));
        let read = || Ok(format!("v{}", look(&looks)).into_bytes());
        let Ok((data, version)) = read_steady(version, read) else { panic!("{writes}: not read") };
        let (data, version) = (String::from_utf8_lossy(&data).into_owned(), version);
        let number = |v: &str| v.trim_start_matches('v').parse::<usize>().unwrap_or(usize::MAX);
        assert!(number(&version) <= number(&data), "{writes} writes: {data} under version {version}");
        // It stopped changing in time: then they belong together.
        assert!(writes > 3 || version == data, "{writes} writes: {data} under version {version}");
        assert!(looks.get() < 20, "{writes} writes: it ends");
    }
}

#[test]
fn s495_a_file_that_is_gone_is_an_error() {
    let gone = || Err(Bad::new(404, "no such file"));
    assert!(read_steady(|| Ok("v1".into()), gone).is_err());
    assert!(read_steady(|| Err(Bad::new(404, "no such file")), || Ok(Vec::new())).is_err());
}
