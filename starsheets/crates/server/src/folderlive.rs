//! Folder changes pushed to open tabs (card 296, 26-A slice 2; plan "Push to tabs"). A Drive tab
//! keeps one WebSocket to `/api/folders/live` and says which folders it shows (the folder on
//! screen and the folders open in its tree), each with a number it chose:
//!
//! - tab -> server: `{"watch": [[1, "ann/Holiday"], [2, "ann"]]}` (replaces the last list);
//! - server -> tab: `{"live": [1, 2]}` once per list: the watched folders whose change source
//!   is live (changesource.rs), so the tab need not look at them itself;
//! - server -> tab: `{"changed": [1]}` within about a second of the change source reporting
//!   that folder (2 s quiet first, changesource.rs).
//!
//! Privacy (data checklist class 11): the server never sends a path, a name or a person, only
//! the tab's own numbers back. A folder is matched only if the signed-in person may see it,
//! checked again for every change (sharing can end while the tab is open); a folder they can't
//! see is never answered, so the answer tells nothing about whether it exists.

use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use tokio::sync::broadcast;

use crate::{Shared, auth, changesource, lines, mounts, sharing, store};

/// (store root, folder relative to the store) for every change the change source settles.
static CHANGES: LazyLock<broadcast::Sender<(String, String)>> = LazyLock::new(|| broadcast::channel(1024).0);

/// The most folders one tab may watch (its shown folder plus its open tree).
pub const MAX_WATCHES: usize = 256;
/// The longest folder path a tab may name.
const MAX_PATH: usize = 4096;

/// The change source reported `folder` (relative to the store at `root`): tell the tabs.
pub fn folder_changed(root: &Path, folder: &str) {
    let _ = CHANGES.send((root.display().to_string(), folder.to_string()));
}

/// Whether `user` may list `folder` (relative to the store), by the same rules as
/// `GET /api/files?folder=` for extra folders and the Drive list for everything else.
pub fn can_see(store: &store::Store, auth: bool, user: Option<&auth::User>, folder: &str) -> bool {
    if !store.spaces {
        // No accounts: one store everyone signed in shares.
        return true;
    }
    let Some(u) = user else { return !auth };
    let private = mounts::private_path(folder);
    let extra = private || mounts::server_folders(store).iter().any(|f| mounts::within(folder, &f.path));
    let access = || sharing::Access::new(store, auth, Some(u));
    if extra {
        mounts::choices(store, u).values().any(|root| mounts::within(folder, root)) || (private && access().folder_listed(folder))
    } else {
        access().folder_listed(folder)
    }
}

/// Whether the root `folder` is in hears its changes live (no checking needed by the tab).
fn is_live(store: &store::Store, folder: &str) -> bool {
    let label =
        mounts::server_folders(store).into_iter().find(|f| mounts::within(folder, &f.path)).map_or_else(|| "My files".to_string(), |f| f.path);
    changesource::status().iter().any(|r| r.label == label && r.method == changesource::Method::Live)
}

/// The tab's watch list from its message: (number, folder), at most [`MAX_WATCHES`]; odd paths
/// (`..`, absolute, too long) are dropped.
pub fn parse_watch(v: &Value) -> Option<Vec<(u64, String)>> {
    let list = v.get("watch")?.as_array()?;
    Some(
        list.iter()
            .filter_map(|e| Some((e.get(0)?.as_u64()?, e.get(1)?.as_str()?)))
            .filter(|(_, p)| p.len() <= MAX_PATH)
            .filter_map(|(n, p)| Some((n, store::rel(Some(p)).ok()?)))
            .take(MAX_WATCHES)
            .collect(),
    )
}

/// The numbers of `watches` that `changed` (a folder) concerns and `user` may see.
pub fn matches(app: &crate::App, user: Option<&auth::User>, watches: &[(u64, String)], changed: Option<&str>) -> Vec<u64> {
    watches.iter().filter(|(_, p)| changed.is_none_or(|c| c == p)).filter(|(_, p)| can_see(&app.store, app.auth, user, p)).map(|(n, _)| *n).collect()
}

pub async fn ws(State(app): State<Shared>, headers: HeaderMap, upgrade: WebSocketUpgrade) -> Response {
    let revoked = crate::devices::REVOKED.subscribe();
    let line = crate::session_line(&app, &headers);
    // Card 334 slice 3: who is asking, worked out once (was twice: the check, then the person).
    let user = crate::current_user(&app, &headers);
    if app.auth && user.is_none() {
        return crate::please_sign_in(&app, &headers).into_response();
    }
    let device = crate::guard::device_token(&headers).filter(|_| app.auth).map(|t| crate::devices::hash(&t));
    upgrade.max_message_size(256 * 1024).on_upgrade(move |mut socket| async move {
        tokio::select! {
            biased;
            () = lines::over(&app, line.as_ref()) => lines::close(&mut socket).await,
            () = connection(&app, &mut socket, user, device, revoked, line.as_ref()) => {}
        }
    })
}

async fn connection(
    app: &Shared,
    socket: &mut WebSocket,
    user: Option<auth::User>,
    device: Option<String>,
    mut revoked: tokio::sync::watch::Receiver<u64>,
    line: Option<&std::sync::Arc<lines::Line>>,
) {
    let mut changes = CHANGES.subscribe();
    let root = app.store.root.display().to_string();
    let mut watches: Vec<(u64, String)> = Vec::new();
    let mut ping = tokio::time::interval(Duration::from_secs(30));
    ping.tick().await;
    loop {
        // What to send this time round: (key, numbers).
        let out: Option<(&str, Vec<u64>)> = tokio::select! {
            gone = revoked.changed(), if device.is_some() => {
                if gone.is_err() || !crate::devices::is_live(&app.store, device.as_deref().unwrap_or_default()) {
                    break;
                }
                None
            },
            _ = ping.tick() => {
                if socket.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
                None
            },
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Text(t))) => {
                    let Some(list) = serde_json::from_str::<Value>(&t).ok().as_ref().and_then(parse_watch) else { continue };
                    watches = list;
                    let (a, u, w) = (app.clone(), user.clone(), watches.clone());
                    let live = crate::lockstat::spawn_blocking(move || {
                        w.iter().filter(|(_, p)| can_see(&a.store, a.auth, u.as_ref(), p) && is_live(&a.store, p)).map(|(n, _)| *n).collect::<Vec<_>>()
                    })
                    .await
                    .unwrap_or_default();
                    Some(("live", live))
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(_)) => None,
            },
            event = changes.recv() => {
                // Missed some (very many at once): every watched folder may have changed.
                let changed = match event {
                    Ok((r, f)) if r == root => Some(f),
                    Ok(_) => continue,
                    Err(broadcast::error::RecvError::Lagged(_)) => None,
                    Err(broadcast::error::RecvError::Closed) => break,
                };
                if watches.is_empty() {
                    continue;
                }
                let (a, u, w) = (app.clone(), user.clone(), watches.clone());
                let hit = crate::lockstat::spawn_blocking(move || matches(&a, u.as_ref(), &w, changed.as_deref())).await.unwrap_or_default();
                (!hit.is_empty()).then_some(("changed", hit))
            },
        };
        // A change made after its sign-in ended is not told (its caller closes the line).
        if line.is_some_and(|l| l.is_over()) {
            return std::future::pending().await;
        }
        if let Some((key, list)) = out
            && socket.send(Message::Text(json!({ key: list }).to_string().into())).await.is_err()
        {
            break;
        }
    }
}
