//! The words of a cell that was being typed in when the page loaded itself again (live.rs), kept in this
//! tab's own store. A kept draft belongs to the person who typed it (card 647): the key names their
//! account by its id. Only that person's page reads, writes or removes it. No browser here, so that tests
//! reach it.

use serde_json::Value as Json;
use starbase_design::unsent::Store;

/// Whose page this is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Owner {
    /// The account's id.
    Account(String),
    /// Sign-in is switched off on this server: there are no accounts.
    NoAccounts,
}

/// `account`, `named`: the id and the username of the person this page was loaded for, as far as the
/// server's replies said; `may_enter`: the server said that this page may be used. None: not known (yet),
/// and then nothing is kept or shown.
pub fn owner(account: Option<String>, named: bool, may_enter: bool) -> Option<Owner> {
    match account {
        Some(id) => Some(Owner::Account(id)),
        None => (may_enter && !named).then_some(Owner::NoAccounts),
    }
}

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

/// The kept draft, once: the file is on the page and takes it.
pub fn take(store: &dyn Store, owner: &Owner, file: &str) -> Option<Json> {
    let v = read(store, owner, file)?;
    store.remove(&key(owner, file));
    Some(v)
}

fn read(store: &dyn Store, owner: &Owner, file: &str) -> Option<Json> {
    serde_json::from_str(&store.get(&key(owner, file))?).ok()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "draft_tests.rs"]
mod tests;
