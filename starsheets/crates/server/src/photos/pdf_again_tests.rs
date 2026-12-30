//! A PDF without a picture is not drawn again each time it is asked for, but at once when it changed;
//! and only so many wait for their picture.

use super::http::get;
use super::preview_lock_tests::server;
use super::*;
use crate::{Shared, thumbs};

/// These tests share the one place where PDFs are drawn.
static ALONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn good() -> Vec<u8> {
    let mut b = b"%PDF-1.4\n".to_vec();
    let mut at = Vec::new();
    for o in
        ["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>", "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] >>"]
    {
        at.push(b.len());
        b.extend(format!("{} 0 obj\n{o}\nendobj\n", at.len()).bytes());
    }
    let xref = b.len();
    b.extend(b"xref\n0 4\n0000000000 65535 f \n");
    b.extend(at.iter().flat_map(|o| format!("{o:010} 00000 n \n").into_bytes()));
    b.extend(format!("trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").bytes());
    b
}

/// Ann's PDF with these bytes: its place on the disk, its id and the address of its picture.
fn pdf(app: &Shared, name: &str, bytes: &[u8]) -> (PathBuf, String, String) {
    let path = format!("ann/Docs/{name}");
    let full = app.store.full(&path);
    std::fs::write(&full, bytes).unwrap();
    let id = app.store.synced_index().unwrap().into_iter().find(|(_, p)| *p == path).unwrap().0;
    let url = format!("/api/files/{id}/thumb");
    (full, id, url)
}

fn draws(id: &str) -> u64 {
    crate::media::TILE_DRAWS.lock().unwrap().get(id).copied().unwrap_or(0)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pdf_without_a_picture_is_drawn_again_only_when_it_changed() {
    let _alone = ALONE.lock().await;
    let (app, _) = server("pdf-again").await;
    let good = good();
    let (full, id, url) = pdf(&app, "Damaged.pdf", &vec![b'x'; good.len()]);
    let stranger = get(&app, &url, Some("bob"), &[]).await;
    for _ in 0..3 {
        assert_eq!(get(&app, &url, Some("ann"), &[]).await.status, 404);
    }
    assert_eq!(draws(&id), 1, "asked three times, drawn once");
    // Who may not see the file gets the answer from before, known or not.
    let after = get(&app, &url, Some("bob"), &[]).await;
    assert_eq!((after.status, &after.json), (stranger.status, &stranger.json));
    assert_eq!(after.status, 403);
    // Repaired with a copy of the same size and date: drawn at once.
    let date = std::fs::metadata(&full).unwrap().modified().unwrap();
    std::fs::write(&full, &good).unwrap();
    std::fs::File::options().write(true).open(&full).unwrap().set_modified(date).unwrap();
    let g = get(&app, &url, Some("ann"), &[]).await;
    assert_eq!((g.status, draws(&id)), (200, 2), "{}", g.json);
    assert!(g.bytes.starts_with(b"\x89PNG"));
}

/// Those over the limit get "no picture" at once (a 503 would tell the page the server is away), the others
/// their picture; two who wait for the same damaged file have it drawn once.
#[tokio::test(flavor = "multi_thread")]
async fn only_so_many_wait_for_a_pdf() {
    let _alone = ALONE.lock().await;
    let (app, _) = server("pdf-wait").await;
    let (_, id, url) = pdf(&app, "Good.pdf", &good());
    let (_, bad_id, bad) = pdf(&app, "Damaged.pdf", b"%PDF-1.4 nothing here");
    let turn = thumbs::pdf_turn().await.unwrap();
    let ann = format!("{}={}", crate::COOKIE, crate::auth::new_session(&app.store, "ann").unwrap());
    let ask = |url: &str| {
        let (app, url, ann) = (app.clone(), url.to_string(), ann.clone());
        tokio::spawn(async move { get(&app, &url, None, &[(axum::http::header::COOKIE, &ann)]).await.status })
    };
    let mut asked: Vec<_> = (0..thumbs::MAX_PDF_WAITING).map(|i| ask(if i < 2 { &bad } else { &url })).collect();
    let end = Instant::now() + Duration::from_secs(60);
    while thumbs::pdfs_waiting() < thumbs::MAX_PDF_WAITING {
        assert!(Instant::now() < end, "{} wait", thumbs::pdfs_waiting());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let over = tokio::time::timeout(Duration::from_secs(20), get(&app, &url, Some("ann"), &[])).await.expect("answered at once");
    assert_eq!((over.status, draws(&id)), (404, 0));
    // Somebody who closed the page leaves the row.
    let gone = asked.pop().unwrap();
    gone.abort();
    assert!(gone.await.is_err());
    assert_eq!(thumbs::pdfs_waiting(), thumbs::MAX_PDF_WAITING - 1);
    drop(turn);
    for (i, a) in asked.into_iter().enumerate() {
        assert_eq!(a.await.unwrap(), if i < 2 { 404 } else { 200 });
    }
    assert_eq!((draws(&id), draws(&bad_id), thumbs::pdfs_waiting()), (1, 1, 0));
    // Turned away for the crowd is not remembered as "no picture".
    assert_eq!(get(&app, &url, Some("ann"), &[]).await.status, 200);
}

/// Only a drawing that was begun can be remembered: a reader that didn't start says nothing about the file.
#[test]
fn a_reader_that_did_not_start_is_no_answer() {
    let file = || {
        let p = tmp("pdf-start").join("a.pdf");
        std::fs::write(&p, good()).unwrap();
        std::fs::File::open(p).unwrap()
    };
    let memory = decode::MIN_PDF_MEMORY;
    assert!(decode::run_pdf(Path::new("/nowhere/server"), file(), memory).is_err());
    assert!(matches!(decode::run_pdf(Path::new("/bin/false"), file(), memory), Ok(Err(_))), "started, and failed");
    // The server that doesn't know its own program draws nothing itself; these tests do.
    assert!(pdf_tile_by(None, false, file(), memory).is_err());
    assert!(matches!(pdf_tile_by(None, true, file(), memory), Ok(Ok(_))));
}
