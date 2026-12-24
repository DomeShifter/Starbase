//! The rows after My files and the added folders, built once for Drive and Photos (card 316 A+):
//! the "Shared with me" heading with the folders shared with me under it, "Shared drives" when
//! the server has them, and for the owner "Everyone's files" (other accounts only).
//! Pure data, no egui: each app fills [`Sources`] and calls [`source_nodes`].

use super::{Access, Kind, Load, Node};

/// The heading row that holds the folders shared with me.
pub const HEAD_SHARED: &str = "h:shared";
/// The heading row of the shared drives (card 303 fills it).
pub const HEAD_DRIVES: &str = "h:drives";
/// Everyone's files (owner only).
pub const HEAD_EVERYONE: &str = "e:";
/// Shared folders listed up to this many open the heading by default; more start closed.
pub const SHARED_OPEN_UP_TO: usize = 8;

/// A heading row is not a folder: it takes no drop, no rename and no right-click menu.
pub fn is_heading(id: &str) -> bool {
    id == HEAD_SHARED || id == HEAD_DRIVES || id == HEAD_EVERYONE
}

/// The folder a row stands for: its id without the part's mark (`s:` shared with me, `d:` a
/// shared drive, `e:` Everyone's files). My files' rows have none.
pub fn row_path(id: &str) -> &str {
    ["s:", "d:", "e:"].iter().find_map(|mark| id.strip_prefix(mark)).unwrap_or(id)
}

/// One folder somebody shared with me (a top of the Shared with me part).
#[derive(Clone, Debug)]
pub struct SharedTop {
    pub path: String,
    pub name: String,
    /// Who shared it ("Sam").
    pub owner_name: String,
    pub access: Access,
    pub count: Option<u64>,
    pub load: Load,
}

/// What an app knows; [`source_nodes`] turns it into tree rows.
pub struct Sources<'a> {
    pub shared: Vec<SharedTop>,
    /// Single files, albums and photos shared with me: counted in the heading with the folders.
    pub shared_extra: u64,
    /// Shared drives (card 303); None until the server has them.
    pub drives: Option<Vec<Node>>,
    /// Every account's space: (space, person's name).
    pub spaces: Vec<(String, String)>,
    /// My own space (never repeated under Everyone's files).
    pub me: &'a str,
    pub admin: bool,
    pub accounts: bool,
    /// The folders directly inside a folder, by path.
    pub children: &'a dyn Fn(&str) -> Vec<String>,
    /// A row for a folder: `(prefix, path, kind)` gives id `<prefix>:<path>`, its count, colour,
    /// load state, access and whether it has folders inside; the caller sets nothing else.
    pub folder_node: &'a dyn Fn(&str, &str, Kind) -> Node,
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Walks a folder and everything inside it into `out`, the top under `parent`.
fn walk(s: &Sources, out: &mut Vec<Node>, pre: &str, kind: Kind, top: Node, parent: &str) {
    let mut stack = vec![(top, Some(parent.to_string()))];
    while let Some((mut n, parent)) = stack.pop() {
        n.parent = parent;
        let path = n.id.split_once(':').map_or(n.id.clone(), |(_, p)| p.to_string());
        let id = n.id.clone();
        let kids = (s.children)(&path);
        n.has_children = n.has_children || !kids.is_empty();
        out.push(n);
        for k in kids {
            let mut c = (s.folder_node)(pre, &k, kind);
            c.name = name_of(&k).to_string();
            c.owner = None;
            stack.push((c, Some(id.clone())));
        }
    }
}

/// The rows after My files and the added folders (see the module words).
pub fn source_nodes(s: &Sources) -> Vec<Node> {
    let mut out = Vec::new();
    if !s.accounts {
        return out;
    }
    out.push(Node {
        id: HEAD_SHARED.into(),
        parent: None,
        name: "Shared with me".into(),
        kind: Kind::Shared,
        count: Some(s.shared.len() as u64 + s.shared_extra),
        load: Load::Ready,
        has_children: !s.shared.is_empty(),
        ..Default::default()
    });
    for t in &s.shared {
        let mut n = (s.folder_node)("s", &t.path, Kind::Shared);
        n.name = t.name.clone();
        n.owner = Some(t.owner_name.clone());
        n.access = t.access;
        n.count = t.count;
        n.load = t.load;
        walk(s, &mut out, "s", Kind::Shared, n, HEAD_SHARED);
    }
    if let Some(drives) = &s.drives {
        out.push(Node {
            id: HEAD_DRIVES.into(),
            parent: None,
            name: "Shared drives".into(),
            kind: Kind::Drives,
            count: Some(drives.iter().filter(|n| n.parent.is_none()).count() as u64),
            load: Load::Ready,
            has_children: !drives.is_empty(),
            ..Default::default()
        });
        for d in drives {
            let mut d = d.clone();
            if d.parent.is_none() {
                d.parent = Some(HEAD_DRIVES.into());
            }
            out.push(d);
        }
    }
    let others: Vec<&(String, String)> = s.spaces.iter().filter(|(sp, _)| sp != s.me).collect();
    if s.admin && !others.is_empty() {
        let at = out.len();
        let mut total: Option<u64> = None;
        for (sp, person) in others.iter().map(|x| (&x.0, &x.1)) {
            let mut n = (s.folder_node)("e", sp, Kind::Everyone);
            n.name = person.clone();
            n.owner = None;
            if let Some(c) = n.count {
                *total.get_or_insert(0) += c;
            }
            walk(s, &mut out, "e", Kind::Everyone, n, HEAD_EVERYONE);
        }
        out.insert(
            at,
            Node {
                id: HEAD_EVERYONE.into(),
                parent: None,
                name: "Everyone's files".into(),
                kind: Kind::Everyone,
                access: Access::Shared(others.len() as u32),
                count: total,
                load: Load::Ready,
                has_children: true,
                ..Default::default()
            },
        );
    }
    out
}
