//! "@" mentions in comments, as in Google Sheets: the shared comment box (design
//! `ui::comment_composer`, card 113) lists the people the file is shared with (and its owner)
//! and writes "@Name". This file is Sheets' network side: it loads those people from the Share
//! data (`api/files/<id>/sharing`, so only in the web app, for a file saved on the server) and,
//! when a comment is sent, records the people it names (`POST api/files/<id>/mentions`), which
//! marks the file for them in their file list until they open it.

use std::cell::RefCell;

use starbase_design::ui::comment_composer::Person;

#[derive(Default)]
struct State {
    /// The open file's id, and who may be mentioned in it.
    file: Option<String>,
    people: Vec<Person>,
    /// What the list showed last frame (the test hook reads this): (query, names).
    shown: Option<(String, Vec<String>)>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Tells the list which server file is open (None: not saved on the server, no mentions). Loads
/// the people when the file changes.
#[cfg(target_arch = "wasm32")]
pub fn set_file(id: Option<String>, ctx: &egui::Context) {
    let changed = STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.file == id {
            return false;
        }
        s.file = id.clone();
        s.people.clear();
        true
    });
    if changed && let Some(id) = id {
        load(&id, ctx);
    }
}

#[cfg(target_arch = "wasm32")]
fn load(id: &str, ctx: &egui::Context) {
    use crate::files::{Method, fetch};
    let (id, ctx) = (id.to_string(), ctx.clone());
    wasm_bindgen_futures::spawn_local(async move {
        let Ok((s, _, bytes)) = fetch(Method::Get, &format!("api/files/{id}/sharing"), None, None).await else { return };
        if s >= 400 {
            return;
        }
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
        let me = crate::account::me().map(|m| m.username).unwrap_or_default();
        let people = people_of(&v, &me);
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            if s.file.as_deref() == Some(id.as_str()) {
                s.people = people;
            }
        });
        ctx.request_repaint();
    });
}

/// Who may be mentioned, from the sharing reply's `people` (everyone but `me`).
#[cfg(any(target_arch = "wasm32", test))]
pub fn people_of(sharing: &serde_json::Value, me: &str) -> Vec<Person> {
    sharing["people"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some(Person { username: p["username"].as_str()?.to_string(), name: p["name"].as_str()?.to_string() }))
        .filter(|p| p.username != me)
        .collect()
}

/// Who the comment box's "@" list offers now.
pub fn people() -> Vec<Person> {
    STATE.with(|s| s.borrow().people.clone())
}

/// What the box's "@" list shows this frame (for the test hook).
pub fn set_shown(list: Option<(String, Vec<String>)>) {
    STATE.with(|s| s.borrow_mut().shown = list);
}

/// A comment was sent naming `users`: record them (a failure is ignored; the comment is saved
/// either way). Returns the request it sends: (file id, body), or None when there is nothing to record.
pub fn record(users: Vec<String>) -> Option<(String, serde_json::Value)> {
    let file = STATE.with(|s| s.borrow().file.clone());
    let file = file.filter(|_| !users.is_empty())?;
    let body = serde_json::json!({ "users": users });
    #[cfg(target_arch = "wasm32")]
    {
        let (file, body) = (file.clone(), serde_json::to_vec(&body).unwrap_or_default());
        wasm_bindgen_futures::spawn_local(async move {
            use crate::files::{Method, fetch};
            let _ = fetch(Method::Post, &format!("api/files/{file}/mentions"), Some(body), None).await;
        });
    }
    Some((file, body))
}

#[cfg(test)]
/// Tests: pretend the file `id` is open with these people.
pub fn set_for_test(id: Option<&str>, people: Vec<Person>) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.file = id.map(str::to_string);
        s.people = people;
    });
}

#[cfg(target_arch = "wasm32")]
/// For the test hook: who could be mentioned, and what the list shows now.
pub fn test_state() -> serde_json::Value {
    STATE.with(|s| {
        let s = s.borrow();
        serde_json::json!({
            "people": s.people.iter().map(|p| serde_json::json!({ "username": p.username, "name": p.name })).collect::<Vec<_>>(),
            "open": s.shown.is_some(),
            "query": s.shown.as_ref().map(|(q, _)| q),
            "names": s.shown.as_ref().map(|(_, n)| n),
        })
    })
}
