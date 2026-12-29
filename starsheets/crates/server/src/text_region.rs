//! Card 668: a text file (.csv, .tsv) says nothing about the region of its dates. It is read with its owner's (their
//! Sheets formats), never with that of whoever happens to open it first: 03/04/2026 is one day for everybody.

use gridcraft_engine::Session;
use serde_json::json;
use starsheets_sync::InputLocale;
use starsheets_sync::region::file_region;

use crate::store::Store;
use crate::{auth, sharing, spaces};

/// The region of `owner`'s text files. Nobody (a shared drive, no sign-in), nothing chosen or a setting that can't be
/// read: day first.
pub(crate) fn of(store: &Store, owner: &str) -> InputLocale {
    let who = auth::users(store).into_iter().find(|u| u.username == owner);
    let settings = who.and_then(|u| spaces::settings(store, &u).ok());
    file_region(settings.as_ref().and_then(|s| s.get("sheets.formats")).and_then(|f| f.get("v")))
}

/// [`of`] the owner of the file at `path`.
pub(crate) fn of_file(store: &Store, path: &str) -> InputLocale {
    // Any other kind of file says itself what its dates are.
    if starbase_templates::kinds::holds_one_sheet(path) { of(store, &sharing::owner_of(store, path)) } else { file_region(None) }
}

/// Opens the file `name` with `bytes` in a session of its own, read with `region` when it is a text file.
pub(crate) fn open(name: &str, bytes: &[u8], region: &InputLocale) -> Result<Session, String> {
    if let Some(why) = starbase_templates::kinds::not_text(name, bytes) {
        return Err(why.into());
    }
    let bytes = starbase_templates::kinds::whole_letters(name, bytes);
    let mut s = Session::new();
    let _turn = starbase_templates::kinds::holds_one_sheet(name).then(|| region.enter());
    s.execute("file.open", json!({ "name": name, "base64": gridcraft_engine::io::base64_encode(bytes) })).map_err(|e| e.to_string())?;
    Ok(s)
}
