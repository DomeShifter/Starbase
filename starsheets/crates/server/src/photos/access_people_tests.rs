//! Card 356 S3a2: a real face for the access sweep (`access_sweep_tests.rs`), kept the way the face
//! worker would keep it, so People and face-picture routes answer from real data.

use std::time::{Duration, Instant};

use super::*;
use crate::photos::faces::{self, Found};

/// Keeps one face (direction `axis` of the embedding) on the picture at `path`, once Photos has
/// read it; returns the face's number. Faces on different axes stay apart (loose, one each).
pub(crate) async fn seed_face(app: &crate::Shared, path: &str, axis: usize) -> i64 {
    let ph = service(&app.store).expect("photos service");
    let t = Instant::now();
    let thumb = loop {
        testkit::settle_async(&ph).await;
        if let Some((t, _)) = ph.with_db(faces::thumb_paths).unwrap().into_iter().find(|(_, p)| p == path) {
            break t;
        }
        assert!(t.elapsed() < Duration::from_secs(30), "{path} was never read");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let model = ph.face_model().to_string();
    let mut emb = vec![0.0f32; 4];
    emb[axis % 4] = 1.0;
    let found = Found { x: 0.1, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb };
    ph.with_db(|ix| faces::keep(ix, &thumb, &model, &[found])).unwrap();
    ph.with_db(|ix| faces::faces(ix, &model)).unwrap().into_iter().find(|f| f.thumb == thumb).expect("the kept face").id
}

/// Waits until Photos has read everything there is now.
pub(crate) async fn settled(app: &crate::Shared) {
    testkit::settle_async(&service(&app.store).expect("photos service")).await;
}
