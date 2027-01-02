//! "Save my text as a copy" (card 680): not built yet, only what the tests call.

use super::state::{Notes, Response, ShelfRow};

pub(super) const KEEP: &str = "Save my text as a copy";

pub(super) fn may_keep(_status: u16, _opened_as: &str) -> bool {
    false
}

/// A call for `app.rs`.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Ask {
    pub token: String,
    pub press: u32,
    pub call: Call,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Call {
    List,
    Create { name: String, request: String },
    Read(String),
    Save { id: String, version: String, bytes: Vec<u8> },
}

impl Ask {
    pub(super) fn answer(&self, _status: u16, _version: String, _bytes: Vec<u8>) -> Response {
        Response::NotSeen
    }
}

impl Notes {
    pub(super) fn can_keep(&self) -> bool {
        false
    }

    pub(super) fn copy_press(&mut self) {}

    pub(super) fn copy_goes(&mut self) -> Option<Ask> {
        None
    }

    pub(super) fn take_copy(&mut self) -> Option<ShelfRow> {
        None
    }
}
