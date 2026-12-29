//! The home screen's side of the test hook (`crate::testhook`, app/TESTING.md): what it shows, as
//! JSON, and the few things a test can do on it without clicking.

use serde_json::json;

#[cfg(target_arch = "wasm32")]
use super::Item;
use super::{Home, Json, LOCKED_PHOTOS_VISIBLE, View, name_of};

impl Home {
    /// Where the home screen is and what it lists, in the order shown.
    pub(crate) fn test_state(&self) -> Json {
        let (folders, files) = self.contents();
        let view = match &self.view {
            Some(View::Mine(p)) => json!({ "mine": p }),
            Some(View::Shared(p)) => json!({ "shared": p }),
            Some(View::Sharing) => json!("sharing"),
            Some(View::Recent) => json!("recent"),
            Some(View::Starred) => json!("starred"),
            Some(View::Bin) => json!("bin"),
            Some(View::Storage) => json!("storage"),
            Some(View::Everyone(p)) => json!({ "everyone": p }),
            Some(View::Kind(k)) => json!({ "kind": k }),
            Some(View::Drives) => json!("drives"),
            Some(View::Drive(id, p)) => json!({ "drive": id, "path": p }),
            Some(View::DriveBin(id)) => json!({ "drive_bin": id }),
            None => Json::Null,
        };
        // The app selector's other-apps panel (card 68): its icons are targets "apps:<slug>".
        #[cfg(target_arch = "wasm32")]
        let apps_open = super::header::apps_open();
        #[cfg(not(target_arch = "wasm32"))]
        let apps_open = false;
        #[cfg(target_arch = "wasm32")]
        let kanban = self.kanban.as_ref().map(|k| k.test_state());
        #[cfg(not(target_arch = "wasm32"))]
        let kanban: Option<Json> = None;
        #[cfg(target_arch = "wasm32")]
        let notes = self.notes.as_ref().map(|n| n.test_state());
        #[cfg(not(target_arch = "wasm32"))]
        let notes: Option<Json> = None;
        let mut tree = self.ftree.snapshot();
        tree["scope"] = json!(if self.lazy.scope_all { "all" } else { "this" });
        tree["view_only"] = json!(self.view_only());
        tree["menu_open"] = json!(self.grid.menu_open);
        let (access, load) = self.shown_state();
        tree["share_blocked"] = json!(crate::foldertree::share_blocked(access, load));
        // The folder title block (card 170): chip, count line, reason under Share, note.
        tree["head"] = self.head_shown.clone();
        let mut photos = self.photos.test_state(self.photo_folder().is_some());
        photos["head"] = self.head_shown.clone();
        // Side-menu counts by row key (null = not loaded yet, shown as no number).
        photos["menu_counts"] = self.photo_menu_counts_json();
        json!({
            // The left-bar folder tree and the scope switch (card tree, PR 2).
            "tree": tree,
            "kanban": kanban,
            // A board clicked on the Kanban home, until it has opened (card 235).
            "board_to_open": self.pending_board,
            "notes": notes,
            // The "+ New" button of the top bar (targets "New" in Drive, "photos:new" in Photos).
            "new": json!({ "menu_open": self.new_open }),
            "top": self.top_shown.map(|t| json!({
                "app": t.app,
                "search": t.search.map(|r| [r.min.x, r.min.y, r.width(), r.height()]),
                "panel_edge": t.panel_edge,
            })),
            // What Copy put on Starbase's clipboard: how many, and whether it is a cut.
            "selected": self.selected.len(),
            // The last Photos paste: what went where ("copy 1 -> folder"), or why nothing did.
            "photoPaste": self.photo_paste_log,
            // The shared "Press Ctrl+V now" card is showing (a menu Paste on http, card 108).
            "pastePromptShown": starbase_clipboard::prompt_shown(),
            "move_to": self.moves.move_to.as_ref().map(|m| { let mut j = crate::folderpick::snapshot_of(&m.flow.pick); j["cut"] = json!(m.flow.cut); j["error"] = json!(m.flow.error); j["current_rows"] = json!(m.flow.rows().iter().filter(|r| r.current).map(|r| r.name.clone()).collect::<Vec<_>>()); j["count"] = json!(m.items.len()); j }),
            "clipboard": self.clipboard.as_ref().map(|(items, cut)| json!({ "count": items.len(), "cut": cut })),
            // The music bar (musicbar.rs): null while closed.
            "musicBar": self.music.as_ref().map(|m| m.test_state()),
            "preview": self.file_preview.as_ref().map(|p| p.test_state()),
            // The last right-click menu's rows: [{label, rect: [x0, y0, x1, y1]}].
            "menu": self.menu_rects.iter().map(|(l, r)| json!({ "label": l, "rect": [r.min.x, r.min.y, r.max.x, r.max.y] })).collect::<Vec<_>>(),
            "photos": photos,
            // Drive's upload bar (upload_batch.rs).
            "uploads": self.uploads.test_state(),
            // Drive's left list has the "Locked" entry (target "drive:locked").
            "lockedEntry": LOCKED_PHOTOS_VISIBLE && self.photos_available(),
            "view": view,
            "shared_drives": self.drives_state(),
            // The breadcrumb words above the files, in order (card 170: the folder root is "My files").
            "crumbs": self.title().into_iter().map(|(l, _)| l).collect::<Vec<_>>(),
            // Card 133: the extra folders on the left, how many folder reads were asked, and
            // whether the last one stopped early (a capped search).
            "extra_folders": self.lazy.extra_folders,
            // Card 184: ("search_stats": "search" is the typed text) how many folders/files the search matched before only the first SEARCH_SHOWN
            // of each were shown, and the search last sent to the server for text matches; "inside": how far the look inside
            // the files is ("looking", "enough", "done", "unread", "failed").
            "drive_rows_drawn": self.grid.rows_drawn,
            "search_stats": json!({ "matches": [self.finder.search_matches.get().0, self.finder.search_matches.get().1], "shown_cap": super::SEARCH_SHOWN, "asked": self.asked, "inside": self.inside().name(), "runs": self.memo.borrow().search_runs }),
            "lazy": json!({ "asked": self.lazy.asked.len(), "capped": self.lazy.capped.contains(self.finder.search.trim()) }),
            // Which empty page was drawn ("folder", "recent", "starred", "search", "searching", "search_failed", "shared", "kind", "bin",
            // "missing", "loading", "unreachable") or null;
            // buttons are targets "empty:Upload files" / "empty:New folder". The bin's "Delete forever?" dialog:
            // null, "all" (Empty bin) or the item's name; its buttons are targets "bin_purge:cancel" / "bin_purge:ok".
            "empty": if self.unreachable_shown().is_some() && self.purge.empty_kind.is_some() { Some("unreachable") } else { self.purge.empty_kind },
            "bin_confirm": self.purge_state(),
            "bin_count": self.bin_rows().len(),
            // Card 446: whose Bin the list is ("" = mine, "drive=<id>"), "waiting" / "ready" / "failed",
            // the rows shown and the open question's two lines.
            "bin": self.bin_state(),
            "sort": self.commands_state(),
            "list": self.list,
            "view_opts": json!({ "cols": self.vo.cols_str(), "grid": self.vo.grid_str() }),
            // Grid card height / picture height for the current size and date setting.
            "card": json!({ "w": self.card_dims().0, "h": self.card_dims().1, "pic": self.card_dims().2 }),
            "storage": self.storage.map(|(u, b, f, t)| json!({ "used": u, "bin": b, "free": f, "total": t, "words": self.storage_words() })),
            "loading": self.loading,
            // Quiet prefetch of Docs and Slides (prefetch.rs): "skipped" / "started" / "done" / null.
            "prefetch": crate::prefetch::test_state(),
            // Details › Versions rows ("16:40 · ann · Current version") and the panel state
            // (selected, menu, naming, can_restore …); targets "history:row-<n>", "history:menu-<n>",
            // "history:menu:restore", "versions download", "versions upload".
            "versions": self.panel.versions.as_ref().map(|(_, c)| super::history::rows(c)),
            "version_panel": self.panel.versions.as_ref().map(|(_, c)| serde_json::from_str::<serde_json::Value>(&c.panel.snapshot()).unwrap_or_default()),
            "details_tab": super::panel::TABS.get(self.panel.tab),
            "panel_open": self.details.is_some(),
            "confirm_public": self.panel.confirm_public.is_some(),
            // The "Change who owns it?" question while a move waits for an answer (null otherwise).
            "move_ask": self.move_ask_text(),
            "activity": self.panel.activity.as_ref().map(|(_, v)| super::activity::rows(v)),
            "search": self.finder.search,
            // Files whose text matched the search, with the snippet shown for each.
            "found": self.finder.found.iter().map(|(id, s)| json!({ "id": id, "snippet": s })).collect::<Vec<_>>(),
            "apps_open": apps_open,
            "filters": { "kind": self.filters.kind, "who": self.filters.who, "when": self.filters.when },
            // The "Sharing" view's rows in the order shown: [{kind, key, name, with, people, link,
            // public}], and the row waiting for a second "Stop sharing" click. Each row's buttons are
            // targets "sharing:manage:<key>" and "sharing:stop:<key>"; the row is "sharing:row:<key>".
            "sharing": self.sharing_test_state(),
            "error": self.error,
            "undo": self.undo.done.iter().map(|a| a.label.clone()).collect::<Vec<_>>(),
            "note": self.note_text(),
            // "Copy to my files" (card 586): the bars, and what its windows show.
            "copies": self.copies_state(),
            "batch": self.batch.job.as_ref().map(|j| j.snapshot()),
            "bigMessage": self.big.message.as_ref().map(|(m, _)| m.text.clone()),
            "bigMove": self.big.jobs.first().map(|j| j.snapshot()),
            // Card 181 row 12: deletes still waiting for their answer, and an undo running (Ctrl+Z
            // or Undo is queued, "Undo follows as soon as…", while either is non-zero).
            "undoWaiting": self.undo.waiting.len(),
            "undoing": self.undo.undoing.is_some(),
            // Actions Ctrl+Z / Undo can still take back (newest last).
            "undoDone": self.undo.done.len(),
            // Card 271: an Undo asked while the last change was still out, waiting to run.
            "undoQueued": !self.undo.queued.is_empty(),
            "folders": folders.iter().map(|f| json!({ "path": f.path, "name": name_of(&f.path) })).collect::<Vec<_>>(),
            "files": files
                .iter()
                .map(|f| {
                    // The tile picture: "ready" (texture loaded), "loading", "none" (plain icon) or null.
                    let thumb = self.thumbs.get(&f.id).map(|(_, t)| match t {
                        super::Thumb::Ready(_) => "ready",
                        super::Thumb::Loading => "loading",
                        super::Thumb::None => "none",
                    });
                    json!({ "id": f.id, "name": f.name, "folder": f.folder, "starred": f.starred, "line": self.drive_row_line(f), "mentioned_by": f.mentioned_by, "kind": super::items::file_kind(&f.name), "thumb": thumb, "rect": self.grid.tile_rects.get(&f.id).map(|r| [r.min.x, r.min.y, r.max.x, r.max.y]) })
                })
                .collect::<Vec<_>>(),
        })
    }

    #[cfg(target_arch = "wasm32")]
    /// `home:folder` {path}, `home:search` {text}, `home:filter` {kind, who, when}, `home:refresh`, `home:move`, `home:delete`, `home:undo`, `home:recent`, `home:starred`,
    /// `home:shared`, `home:bin`; `home:opens` {id} says what opening that file does (without
    /// opening it): `{"opens": "editor" | "preview" | "download", "url"}`.
    pub(crate) fn test_run(&mut self, ctx: &egui::Context, id: &str, params: &Json) -> Result<Json, String> {
        let text = |key: &str| params.get(key).and_then(Json::as_str).map(str::to_string);
        match id {
            "home:folder" => {
                let path = text("path").ok_or("home:folder needs {path}")?;
                self.go_folder(&path);
            }
            "home:search" => self.finder.search = text("text").unwrap_or_default(),
            // {kind: folder|sheet|doc|slides|image|pdf|null, who: 0..2, when: 0..4}
            "home:filter" => {
                self.filters.kind = super::filters::KINDS.iter().map(|(k, _)| *k).find(|k| Some(*k) == text("kind").as_deref());
                let n = |k: &str| params.get(k).and_then(Json::as_u64).unwrap_or(0) as u8;
                (self.filters.who, self.filters.when) = (n("who").min(2), n("when").min(4));
            }
            "home:refresh" => self.refresh(ctx),
            // Undo (undo.rs): `home:move` {files: [id], folders: [path], to} moves as a drag
            // does, `home:delete` {files, folders} bins, `home:undo` is Ctrl+Z.
            "home:move" | "home:delete" => {
                let list = |k: &str| params.get(k).and_then(Json::as_array).into_iter().flatten().filter_map(Json::as_str).map(str::to_string);
                let items: Vec<Item> = list("files").map(Item::File).chain(list("folders").map(|p| Item::Folder(self.dir(&p)))).collect();
                if items.is_empty() {
                    return Err(format!("{id} needs {{files}} or {{folders}}"));
                }
                if id == "home:delete" {
                    self.delete(ctx, items);
                } else {
                    let to = text("to").ok_or("home:move needs {to}")?;
                    self.send_to(ctx, items, to, true);
                }
            }
            "home:undo" => self.undo(ctx),
            // `home:download` {files: [id], folders: [path]}: Download as the menu does it (one
            // file as itself, else one zip); says which address it fetches.
            "home:download" => {
                let list = |k: &str| params.get(k).and_then(Json::as_array).into_iter().flatten().filter_map(Json::as_str).map(str::to_string);
                let items: Vec<Item> = list("files").map(Item::File).chain(list("folders").map(|p| Item::Folder(self.dir(&p)))).collect();
                if items.is_empty() {
                    return Err("home:download needs {files} or {folders}".into());
                }
                let url = if let [Item::File(id)] = items.as_slice() { format!("api/files/{id}") } else { Self::zip_url(&items) };
                self.download_items(ctx, &items);
                return Ok(json!({ "url": url }));
            }
            "home:opens" => {
                let id = text("id").ok_or("home:opens needs {id}")?;
                let f = self.file(&id).ok_or("no such file listed")?;
                let (opens, url) = match super::items::opens_as(&f.name) {
                    super::items::Opens::Editor => ("editor", crate::files::file_url(&id, &f.name)),
                    super::items::Opens::Preview => ("preview", Self::preview_url(&id)),
                    super::items::Opens::Download => ("download", format!("api/files/{id}")),
                };
                return Ok(json!({ "opens": opens, "url": url }));
            }
            // The file preview (filepreview.rs): `home:preview` {id} opens it, `home:preview:close`.
            "home:preview" => {
                let id = text("id").ok_or("home:preview needs {id}")?;
                self.file(&id).ok_or("no such file listed")?;
                self.preview(ctx, &id);
            }
            // `home:music` {id} plays a listed sound file in the bar as a double-click would.
            "home:music" => {
                let id = text("id").ok_or("home:music needs {id}")?;
                self.file(&id).ok_or("no such file listed")?;
                self.play_music(ctx, &id);
            }
            "home:music:close" => self.music = None,
            "home:preview:close" => self.file_preview = None,
            // The command search (commands.rs): `home:command` {id} runs a command as picking it would.
            "home:command" => {
                let id = text("id").ok_or("home:command needs {id}")?;
                self.run_command(ctx, &id);
            }
            "home:recent" => self.navigate(View::Recent),
            // A file-type page of the app selector: {kind: sheet|doc|slides}.
            "home:kind" => {
                let kind = text("kind").ok_or("home:kind needs {kind}")?;
                let kind = ["sheet", "doc", "slides"].into_iter().find(|k| *k == kind).ok_or("kind is sheet, doc or slides")?;
                self.navigate(View::Kind(kind));
            }
            "home:storage" => {
                self.navigate(View::Storage);
                self.load_storage(ctx);
            }
            "home:starred" => self.navigate(View::Starred),
            "home:sharing" => self.navigate(View::Sharing),
            "home:shared" => self.navigate(View::Shared(None)),
            "home:bin" => {
                self.navigate(View::Bin);
                self.load_bin(ctx);
            }
            // Card 250: open a folder in the Photos tab, as a click in its side tree does.
            "home:photos:folder" => {
                let path = text("path").ok_or("home:photos:folder needs {path}")?;
                self.photo_open_tree_folder(ctx, &path);
            }
            id if id.starts_with("home:photos") => return self.photos_test(ctx, id, params),
            _ => return Err(format!("unknown home screen command `{id}`")),
        }
        ctx.request_repaint();
        Ok(json!({ "done": id }))
    }

    /// `home:photos` {on}, `home:photos:edit` {open} (on the picture the viewer shows),
    /// `home:photos:edit:<what>` (photo_edit.rs `test_run`), `home:photos:enable`, `home:photos:sub` {on}, `home:photos:order`
    /// {newest}, `home:photos:open` {index}, `home:photos:key` {key: next, prev, close, zoomin,
    /// zoomout, fit, play, pause}, `home:photos:slideshow` {every, shuffle, play}.
    #[cfg(target_arch = "wasm32")]
    fn photos_test(&mut self, ctx: &egui::Context, id: &str, params: &Json) -> Result<Json, String> {
        let flag = |k: &str, d: bool| params.get(k).and_then(Json::as_bool).unwrap_or(d);
        let now = ctx.input(|i| i.time);
        let folder = self.photo_folder();
        let pm = &mut self.photos;
        match id {
            "home:photos" => pm.set_on(&self.store, flag("on", true)),
            "home:photos:reset_stats" => pm.stats.reset(),
            "home:photos:set_limits" => pm.set_limits(
                params.get("uploads").and_then(Json::as_u64).map(|n| n as usize),
                params.get("at_once").and_then(Json::as_u64).map(|n| n as usize),
            ),
            "home:photos:enable" => {
                let f = folder.ok_or("no folder is shown as photos")?;
                pm.switch(ctx, &self.store, &f, true);
            }
            "home:photos:sub" | "home:photos:order" => {
                if id == "home:photos:sub" {
                    pm.sub.0 = flag("on", true);
                } else {
                    pm.newest_first.0 = flag("newest", true);
                }
                if let Some(f) = folder {
                    pm.pics.clear();
                    pm.list(ctx, &self.store, &f);
                }
            }
            "home:photos:edit" => {
                if params.get("open").and_then(Json::as_bool).unwrap_or(true) {
                    if pm.viewer.is_none() {
                        return Err("the viewer isn't open".into());
                    }
                    super::photo_edit::open(pm, ctx, &self.store);
                } else {
                    pm.editor = None;
                }
            }
            id if id.starts_with("home:photos:edit:") => {
                let ed = pm.editor.as_mut().ok_or("the editor isn't open")?;
                ed.test_run(ctx, &self.store, &id["home:photos:edit:".len()..], params)?;
            }
            "home:photos:locked:unlock" | "home:photos:locked:lock" | "home:photos:locked:idle" | "home:photos:locked:confirm" => {
                pm.locked_test(ctx, &self.store, id, params)?
            }
            "home:photos:map" => pm.map_test(params)?,
            "home:photos:tab" | "home:photos:dups:keep" | "home:photos:select" | "home:photos:place:open" => {
                pm.alb_test(ctx, &self.store, id, params)?
            }
            "home:photos:click" | "home:photos:menu" | "home:photos:bar" | "home:photos:addto" | "home:photos:picker" | "home:photos:note:open" => {
                pm.pick_test(ctx, &self.store, id, params)?
            }
            id if id.starts_with("home:photos:album:") => pm.alb_test(ctx, &self.store, id, params)?,
            "home:photos:open" => {
                let i = params.get("index").and_then(Json::as_u64).unwrap_or(0) as usize;
                if i >= pm.pics.len() {
                    return Err("no such picture".into());
                }
                pm.viewer = Some(super::viewer::Viewer::new(i, pm.pics.len()));
            }
            "home:photos:key" | "home:photos:slideshow" => {
                let v = pm.viewer.as_mut().ok_or("the viewer isn't open")?;
                if id == "home:photos:slideshow" {
                    if let Some(e) = params.get("every").and_then(Json::as_f64) {
                        v.every = e;
                    }
                    if let Some(sh) = params.get("shuffle").and_then(Json::as_bool) {
                        v.set_shuffle(sh, (now * 1000.0) as u64);
                    }
                    if flag("play", true) {
                        v.show = true;
                        v.play(now);
                    } else {
                        v.stop_show();
                    }
                } else {
                    match params.get("key").and_then(Json::as_str).unwrap_or("") {
                        "next" => v.step(1),
                        "prev" => v.step(-1),
                        "zoomin" => v.zoom = (v.zoom * 1.5).min(8.0),
                        "zoomout" => v.zoom = (v.zoom / 1.5).max(1.0),
                        "fit" => v.zoom = 1.0,
                        "play" => {
                            v.show = true;
                            v.play(now);
                        }
                        "pause" => v.playing = false,
                        "close" => pm.viewer = None,
                        k => return Err(format!("unknown key `{k}`")),
                    }
                }
            }
            _ => return Err(format!("unknown photos command `{id}`")),
        }
        ctx.request_repaint();
        Ok(serde_json::json!({ "done": id }))
    }
}
