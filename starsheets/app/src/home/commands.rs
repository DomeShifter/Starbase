//! Drive's part of the shared command search (crates/cmdsearch): Alt+/ lists what Drive can do
//! from here, Ctrl+/ the keyboard shortcuts. Each command is a plain move to somewhere or a view
//! setting; nothing here touches the "+ New" menu or the top bar.

use starbase_cmdsearch::{Command, Mode};

use super::{Home, View};

impl Home {
    /// Every command Drive offers, in the order they are listed.
    pub(super) fn commands(&self) -> Vec<Command> {
        let up = self.up_view().is_some();
        let mixed = self.sort.mixed;
        let c = |id: &str, label: &str, keys: &str| Command::new(id, label, keys);
        let mut all = vec![
            c("go.mine", "Go › My Drive", ""),
            c("go.shared", "Go › Shared with me", ""),
            c("go.sharing", "Go › Shared by me", ""),
            c("go.recent", "Go › Recent", ""),
            c("go.starred", "Go › Starred", ""),
            c("go.bin", "Go › Bin", ""),
            c("go.storage", "Go › Storage", ""),
            c("go.up", "Go › Up one folder", "").enabled(up),
            c("go.back", "Go › Back", "").enabled(!self.back.is_empty()),
            c("go.forward", "Go › Forward", "").enabled(!self.forward.is_empty()),
            c("view.refresh", "View › Refresh the list", ""),
            c("sort.name", "Sort › Sort by name", ""),
            c("sort.date", "Sort › Sort by date modified", ""),
            c("sort.size", "Sort › Sort by size", ""),
            c("sort.flip", if self.sort.descending { "Sort › Sort ascending" } else { "Sort › Sort descending" }, ""),
            c("sort.folders", if mixed { "Sort › Keep folders at the top" } else { "Sort › Mix folders in with files" }, ""),
            c("help.search", "Help › Search every command", "Alt+/"),
            c("help.shortcuts", "Help › Keyboard shortcuts", "Ctrl+/"),
            c("help.about", "Help › About Starbase", ""),
        ];
        if !self.sort_works() {
            all.retain(|c| !c.id.starts_with("sort."));
        } else if !self.has_folders() {
            all.retain(|c| c.id != "sort.folders");
        }
        // Group by, the choices of the Sort menu here (card 616), after the Sort commands.
        let offers = self.group_offers();
        if !offers.is_empty() {
            let at = all.iter().rposition(|c| c.id.starts_with("sort.")).map_or(all.len(), |i| i + 1);
            let none = c("group.none", "Sort › Don't group", "").enabled(self.grouped_by().is_some());
            let by = offers.iter().map(|by| c(&format!("group.{}", by.word()), &format!("Sort › Group by {}", by.label().to_lowercase()), ""));
            let rows: Vec<Command> = std::iter::once(none).chain(by).collect();
            all.splice(at..at, rows);
        }
        all
    }

    /// Takes Alt+/ and Ctrl+/, draws the box and runs what was picked.
    pub(super) fn commands_ui(&mut self, ctx: &egui::Context) {
        if !starbase_design::about::is_open(ctx) {
            self.finder.palette.keys(ctx, true);
        }
        if !self.finder.palette.is_open() {
            return;
        }
        let look = crate::theme::cmd_look();
        let commands = self.commands();
        if let Some(id) = self.finder.palette.ui(ctx, &look, &commands) {
            self.run_command(ctx, &id);
        }
    }

    /// Runs one of the commands above (the test hook's `home:command` calls it too).
    pub(super) fn run_command(&mut self, ctx: &egui::Context, id: &str) {
        match id {
            "go.mine" => {
                if let Some(root) = self.mine_root().map(str::to_owned) {
                    self.navigate(View::Mine(root));
                }
            }
            "go.shared" => self.navigate(View::Shared(None)),
            "go.sharing" => self.navigate(View::Sharing),
            "go.recent" => self.navigate(View::Recent),
            "go.starred" => self.navigate(View::Starred),
            "go.bin" => {
                self.navigate(View::Bin);
                self.load_bin(ctx);
            }
            "go.storage" => {
                self.navigate(View::Storage);
                self.load_storage(ctx);
            }
            "go.up" => {
                if let Some(v) = self.up_view() {
                    self.navigate(v);
                }
            }
            "go.back" => {
                if let Some(v) = self.back.pop() {
                    if let Some(now) = self.view.take() {
                        self.forward.push(now);
                    }
                    self.view = Some(v);
                    self.selected.clear();
                }
            }
            "go.forward" => {
                if let Some(v) = self.forward.pop() {
                    if let Some(now) = self.view.take() {
                        self.back.push(now);
                    }
                    self.view = Some(v);
                    self.selected.clear();
                }
            }
            "view.refresh" => self.refresh(ctx),
            "sort.name" | "sort.date" | "sort.size" => {
                let by = match id {
                    "sort.name" => 0,
                    "sort.date" => 1,
                    _ => 2,
                };
                if self.sort.sort_by != by {
                    self.sort.sort_by = by;
                    self.sort.descending = by != 0;
                    self.save_sort();
                }
            }
            "sort.flip" => {
                self.sort.descending = !self.sort.descending;
                self.save_sort();
            }
            "sort.folders" => {
                self.sort.mixed = !self.sort.mixed;
                self.save_sort();
            }
            "group.none" => self.set_group(None),
            id if let Some(by) = id.strip_prefix("group.").and_then(starbase_design::group::GroupBy::from_word) => self.set_group(Some(by)),
            "help.search" => self.finder.palette.open(Mode::Search),
            "help.shortcuts" => self.finder.palette.open(Mode::Shortcuts),
            "help.about" => starbase_design::about::open(ctx),
            _ => {}
        }
        ctx.request_repaint();
    }

    /// For the test hook: the sort now in force, and the headings it stands under.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn commands_state(&self) -> serde_json::Value {
        serde_json::json!({ "sortBy": self.sort.sort_by, "descending": self.sort.descending, "mixed": self.sort.mixed,
            "group": self.grouped_by().map(|by| by.word()),
            "groups": self.shown_groups().iter().map(|g| serde_json::json!({ "words": g.words, "n": g.n })).collect::<Vec<_>>(),
            // The first names in the order shown, folders included.
            "order": self.shown_order().iter().take(200).map(|i| self.label_of(i)).collect::<Vec<_>>() })
    }
}
