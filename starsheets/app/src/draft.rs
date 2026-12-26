//! The words of a cell that was being typed in when the page loaded itself again (live.rs), kept in this
//! tab's own store. A kept draft belongs to the person who typed it (card 647): the key names their
//! account by its id. Only that person's page reads, writes or removes it. No browser here, so that tests
//! reach it.

use serde_json::Value as Json;
pub use starbase_design::unsent::{Owner, Store, owner};

/// An account's id and a file's id have no slash.
fn key(owner: &Owner, file: &str) -> String {
    match owner {
        Owner::Account(id) => format!("starsheets_draft/account/{id}/{file}"),
        Owner::NoAccounts => format!("starsheets_draft/none/{file}"),
    }
}

/// False: there was no room for it.
pub fn keep(store: &dyn Store, owner: &Owner, file: &str, draft: &Json) -> bool {
    store.set(&key(owner, file), &draft.to_string())
}

/// The kept words, left where they are: the file can't be opened.
pub fn words(store: &dyn Store, owner: &Owner, file: &str) -> Option<String> {
    let v = read(store, owner, file)?;
    v["lost"].as_str().or(v["text"].as_str()).filter(|t| !t.is_empty()).map(str::to_string)
}

/// The kept draft, once: the file is on the page and takes it with `open`. It goes from the store only
/// after that, and stays there when `open` says that it could not.
pub fn give_back(store: &dyn Store, owner: &Owner, file: &str, open: impl FnOnce(&Json) -> bool) {
    if let Some(v) = read(store, owner, file) {
        store.remove(&key(owner, file));
        open(&v);
    }
}

fn read(store: &dyn Store, owner: &Owner, file: &str) -> Option<Json> {
    serde_json::from_str(&store.get(&key(owner, file))?).ok()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "draft_tests.rs"]
mod tests;
