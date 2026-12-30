//! Card 693: a stand-in so that the tests compile before the code.
use std::time::Duration;

use axum::body::Body;

pub(crate) fn paced_by(body: Body, _least: u64, _every: Duration) -> Body {
    body
}
