//! When a file was last saved and by whom (card 640): `X-Last-Save` on `GET files/<id>` and `last_save` in
//! the answer to a save. The apps write it beside the file's name (`starbase_design::saved`).

use serde_json::{Value, json};

use crate::auth::{self, User};
use crate::sharing::Access;
use crate::store::Store;
use crate::{App, spaces};

/// A noted change this many seconds before the file's own time is still that save (its note and its file
/// are written one after the other, and a disk may keep whole or even seconds only).
const SAME_SAVE: i64 = 2;

/// Who made the change that gave `file` its time `at` (username). `None` when something outside Starbase
/// wrote it later than the last change noted here.
pub(crate) fn made_by(store: &Store, file: &str, at: i64) -> Option<(String, i64)> {
    spaces::last_change_kept(store, file).filter(|(_, noted)| noted + SAME_SAVE >= at)
}

/// The facts of `file`, last written at `at`, for `me`: `{"at", "by", "you"}`. Without accounts, or for a
/// guest, nobody is named.
pub(crate) fn facts(app: &App, me: Option<&User>, file: &str, at: i64) -> Value {
    let Some((me, (by, _))) = me.filter(|_| app.auth).zip(made_by(&app.store, file, at)) else { return json!({ "at": at }) };
    let you = me.username == by;
    let name = auth::users(&app.store).into_iter().find(|u| u.username == by).map_or(by, |u| u.name);
    json!({ "at": at, "by": name, "you": you })
}

/// The facts of `file` right after a save, for its answer (`last_save`). Call it without the
/// store lock: only the look-up takes it (that may write the index); the list of changes is read after it.
pub(crate) fn after_save(app: &App, me: Option<&User>, file: &str) -> Option<Value> {
    let path = {
        let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
        Access::path_for(&app.store, app.auth, me, file)
    }?;
    let at = written(&app.store.full(&path))?;
    Some(facts(app, me, file, at))
}

/// When the file at `path` was last written (Unix seconds).
pub(crate) fn written(path: &std::path::Path) -> Option<i64> {
    let at = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    at.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs() as i64)
}
