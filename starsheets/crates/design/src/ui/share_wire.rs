//! What every app's Share wrapper sends and reads (card 355 S5): one reader for the server's
//! `GET …/sharing` reply and one builder for the `POST …/sharing` body, so Sheets, Docs and Slides
//! cannot drift apart. No window code here; it runs the same on the desktop in tests.

use serde_json::{Map, Value as Json, json};

use super::share_dialog::{ShareEvent, SharePerson};
use super::share_public::{PublicLink, PublicSave};
use crate::Role;

/// The sharing answer of one file, as the server gave it.
#[derive(Clone, Debug, Default)]
pub struct ShareLoaded {
    pub people: Vec<SharePerson>,
    pub link: Option<Role>,
    pub you: Role,
    /// `None` for a folder (it has no public link).
    pub public: Option<PublicLink>,
}

/// An account from the server's JSON (`username`, `name`, `colour`, `role`); `me` marks "(you)".
pub fn share_person(p: &Json, me: &str) -> SharePerson {
    let username = p["username"].as_str().unwrap_or("");
    super::know_person(username, p["colour"].as_str().unwrap_or(""));
    SharePerson {
        username: username.into(),
        name: p["name"].as_str().unwrap_or("").into(),
        colour: p["colour"].as_str().unwrap_or("").into(),
        role: p["role"].as_str().and_then(Role::parse),
        you: !me.is_empty() && username == me,
    }
}

impl ShareLoaded {
    /// Reads `GET api/files/<id>/sharing`. `origin` is the page's own address ("https://host").
    /// A missing `you` reads as viewer, so a broken reply never offers an owner's controls.
    pub fn from_reply(v: &Json, me: &str, origin: &str, folder: bool) -> ShareLoaded {
        ShareLoaded {
            people: v["people"].as_array().into_iter().flatten().map(|x| share_person(x, me)).collect(),
            link: v["link"].as_str().and_then(Role::parse),
            you: Role::or_viewer(v["you"].as_str()),
            public: (!folder).then(|| PublicLink::from_reply(&v["public"], origin)),
        }
    }
}

impl ShareEvent {
    /// The body `POST …/sharing` takes: only what changed (the server keeps the rest). `quiet` is
    /// for Undo: the server then adds people back without telling them "shared with you" again.
    pub fn to_body(&self, public: Option<PublicSave>, quiet: bool) -> Option<Json> {
        let ShareEvent::Save { people, link } = self else { return None };
        let mut map = Map::new();
        for (u, w) in people {
            map.insert(u.clone(), json!(w));
        }
        let mut b = json!({ "people": map });
        if let Some(l) = link {
            b["link"] = json!(l);
        }
        if let Some(p) = public {
            b["public"] = p.to_json();
        }
        if quiet {
            b["quiet"] = json!(true);
        }
        Some(b)
    }
}

#[path = "share_wire_tests.rs"]
#[cfg(test)]
mod tests;
