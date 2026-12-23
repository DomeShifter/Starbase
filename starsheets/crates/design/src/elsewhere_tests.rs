#![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]
use super::*;
use std::sync::mpsc::channel;

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("elsewhere-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(p: &Path, b: &[u8]) -> std::io::Result<()> {
    std::fs::write(p, b)
}

fn report(dir: &Path) -> PathBuf {
    let path = dir.join("Report.docx");
    std::fs::write(&path, b"report").unwrap();
    path
}

#[test]
fn a_copy_is_written_and_says_which_file_is_still_open() {
    let dir = folder("copy");
    let path = report(&dir);
    let to = dir.join("Copy of Report.docx");
    for (own, copy, said) in [
        ("Report.docx", true, Some("Saved a copy as \"Copy of Report.docx\". \"Report.docx\" is still the file open here.")),
        ("", true, Some("Saved a copy as \"Copy of Report.docx\". This window goes on with your own file.")),
        ("Report.docx", false, None),
    ] {
        let _ = std::fs::remove_file(&to);
        assert_eq!(put(&to, b"new", copy, Open { path: Some(&path), name: own }, write), Ok(said.map(String::from)));
        assert_eq!(std::fs::read(&to).unwrap(), b"new");
        assert_eq!(std::fs::read(&path).unwrap(), b"report");
    }
}

#[test]
fn the_open_file_is_never_replaced_whatever_its_place_is_called() {
    let dir = folder("open");
    let path = report(&dir);
    std::fs::create_dir(dir.join("sub")).unwrap();
    let mut ways = vec![path.clone(), dir.join("sub/../Report.docx")];
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&dir, dir.join("sub/link")).unwrap();
        ways.push(dir.join("sub/link/Report.docx"));
    }
    for to in ways {
        let r = put(&to, b"new", true, Open { path: Some(&path), name: "Report.docx" }, write);
        assert!(r.as_ref().is_err_and(|why| why.contains("is the file open in this window")), "{}: {r:?}", to.display());
        assert_eq!(std::fs::read(&path).unwrap(), b"report", "{}", to.display());
    }
    // Control: with another file open the same place is written.
    put(&path, b"new", true, Open { path: Some(&dir.join("Other.docx")), name: "Other.docx" }, write).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"new");
}

#[test]
fn a_failed_write_is_said() {
    let dir = folder("fails");
    let r = put(&dir.join("missing/Notes.pdf"), b"x", false, Open { path: None, name: "" }, write);
    assert!(r.as_ref().is_err_and(|why| why.starts_with("Couldn't save \"Notes.pdf\": ")), "{r:?}");
}

#[test]
fn an_answer_is_waited_for_and_used_once() {
    let dir = folder("waits");
    let path = report(&dir);
    let open = Open { path: Some(&path), name: "Report.docx" };
    let mut e = Elsewhere::default();
    let ((yes, a), (no, b), (gone, c)) = (channel(), channel(), channel());
    for rx in [a, b, c] {
        e.ask(rx, b"new".to_vec(), true);
    }
    assert!(e.settle(open, write).is_empty() && !e.is_empty(), "no answer yet");
    no.send(None).unwrap();
    drop(gone);
    assert!(e.settle(open, write).is_empty() && !e.is_empty(), "cancelled: nothing to say, one still waits");
    yes.send(Some(dir.join("Mine.docx"))).unwrap();
    assert_eq!(e.settle(open, write).len(), 1);
    assert!(e.is_empty() && e.settle(open, write).is_empty());
    assert_eq!(std::fs::read(dir.join("Mine.docx")).unwrap(), b"new");
}
