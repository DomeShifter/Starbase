//! Card 316 step 1: the shared builder for the Shared with me heading, Shared drives and
//! Everyone's files (Drive and Photos both call it).

use super::sources::*;
use super::{Access, Kind, Line, Load, Node, Tree};

fn node_for(pre: &str, path: &str, kind: Kind) -> Node {
    Node { id: format!("{pre}:{path}"), name: path.rsplit('/').next().unwrap().into(), kind, count: Some(1), load: Load::Ready, ..Default::default() }
}

/// A tree: My files, then what `source_nodes` gives for `shares` folders shared with me and
/// the spaces `spaces` (me is "me").
fn tree(shares: usize, admin: bool, spaces: &[&str]) -> Tree {
    let shared: Vec<SharedTop> = (0..shares)
        .map(|i| SharedTop {
            path: format!("sam/Reports{i}"),
            name: format!("Reports{i}"),
            owner_name: "Sam".into(),
            access: Access::CanView,
            count: Some(14),
            load: Load::Ready,
        })
        .collect();
    let children = |p: &str| if p == "sam/Reports0" { vec!["sam/Reports0/Q1".to_string()] } else { vec![] };
    let folder_node = |pre: &str, path: &str, kind: Kind| node_for(pre, path, kind);
    let mut nodes = vec![Node { id: "m:me".into(), name: "My files".into(), kind: Kind::MyFiles, has_children: true, ..Default::default() }];
    nodes.extend(source_nodes(&Sources {
        shared,
        shared_extra: 0,
        drives: None,
        spaces: spaces.iter().map(|s| (s.to_string(), s.to_string())).collect(),
        me: "me",
        admin,
        accounts: true,
        children: &children,
        folder_node: &folder_node,
    }));
    Tree { nodes, ..Default::default() }
}

fn ids(t: &Tree) -> Vec<String> {
    t.lines()
        .into_iter()
        .filter_map(|l| match l {
            Line::Row { id, .. } => Some(id),
            _ => None,
        })
        .collect()
}

#[test]
fn order_is_my_files_heading_with_shared_folders_then_everyone() {
    let mut t = tree(2, true, &["me", "sam"]);
    t.apply_defaults();
    t.expanded.insert("e:".into());
    assert_eq!(ids(&t), ["m:me", "h:shared", "s:sam/Reports0", "s:sam/Reports1", "e:", "e:sam"]);
    assert!(t.lines().contains(&Line::Gap), "a gap before Everyone's files");
    // The shared folders are one level under the heading, never top rows (the old bug).
    let depth = |id: &str| t.lines().into_iter().find_map(|l| matches!(&l, Line::Row { id: i, .. } if i == id).then_some(l));
    assert!(matches!(depth("h:shared"), Some(Line::Row { depth: 0, .. })));
    assert!(matches!(depth("s:sam/Reports0"), Some(Line::Row { depth: 1, .. })));
    assert_eq!(t.node("s:sam/Reports0").unwrap().parent.as_deref(), Some("h:shared"));
}

#[test]
fn a_shared_row_says_who_and_what_without_from() {
    let t = tree(1, false, &["me"]);
    assert_eq!(t.note(t.node("s:sam/Reports0").unwrap()).as_deref(), Some("Sam · Can view"));
    assert_eq!(t.note(t.node("h:shared").unwrap()), None);
    assert_eq!(t.node("h:shared").unwrap().count, Some(1));
}

#[test]
fn nine_shares_start_closed_eight_open_and_the_user_wins_afterwards() {
    let mut t = tree(9, false, &["me"]);
    t.apply_defaults();
    assert!(!t.expanded.contains("h:shared"), "9 shares: closed");
    assert_eq!(ids(&t), ["m:me", "h:shared"]);
    let mut t = tree(8, false, &["me"]);
    t.apply_defaults();
    assert!(t.expanded.contains("h:shared"), "8 shares: open");
    // The user closes it; a 9th share arriving later does not reopen it.
    t.toggle("h:shared");
    t.nodes = tree(9, false, &["me"]).nodes;
    t.apply_defaults();
    assert!(!t.expanded.contains("h:shared"));
    // Opened by the user, then a 10th share: stays open.
    let mut t = tree(9, false, &["me"]);
    t.apply_defaults();
    t.toggle("h:shared");
    t.nodes = tree(10, false, &["me"]).nodes;
    t.apply_defaults();
    assert!(t.expanded.contains("h:shared"));
}

#[test]
fn find_shows_above_eight_counting_the_folders_under_the_heading() {
    assert_eq!(tree(2, false, &["me"]).source_count(), 4);
    assert!(tree(9, false, &["me"]).source_count() > super::FIND_ABOVE);
    assert!(tree(2, false, &["me"]).source_count() <= super::FIND_ABOVE);
    // Find "Reports0" with the heading closed still shows the heading and the match.
    let mut t = tree(9, false, &["me"]);
    t.find = "Reports0".into();
    assert_eq!(ids(&t), ["h:shared", "s:sam/Reports0"]);
}

#[test]
fn revealing_a_shared_folder_opens_the_heading() {
    let mut t = tree(9, false, &["me"]);
    t.apply_defaults();
    t.reveal("s:sam/Reports0/Q1");
    assert!(t.expanded.contains("h:shared") && t.expanded.contains("s:sam/Reports0"), "{:?}", t.expanded);
}

#[test]
fn everyone_has_no_own_space_and_is_gone_when_alone() {
    let mut t = tree(0, true, &["me", "sam", "ada"]);
    t.expanded.insert("e:".into());
    assert_eq!(ids(&t), ["m:me", "h:shared", "e:", "e:ada", "e:sam"]);
    assert!(t.node("e:me").is_none());
    assert_eq!(t.node("e:").unwrap().count, Some(2), "other accounts only");
    let t = tree(0, true, &["me"]);
    assert!(t.node("e:").is_none(), "the owner alone: no Everyone's files");
    let t = tree(0, false, &["me", "sam"]);
    assert!(t.node("e:").is_none(), "only the owner sees it");
}

#[test]
fn shared_drives_slot_in_between_when_present() {
    let mut t = tree(1, true, &["me", "sam"]);
    let mut drives = vec![Node { id: "d:Team".into(), name: "Team".into(), kind: Kind::Drives, ..Default::default() }];
    drives.push(Node { id: "d:Team/Plans".into(), parent: Some("d:Team".into()), name: "Plans".into(), kind: Kind::Drives, ..Default::default() });
    let mut s = Sources {
        shared: vec![],
        shared_extra: 0,
        drives: Some(drives),
        spaces: vec![("sam".into(), "Sam".into())],
        me: "me",
        admin: true,
        accounts: true,
        children: &|_| vec![],
        folder_node: &|a, b, c| node_for(a, b, c),
    };
    t.nodes = source_nodes(&s);
    assert_eq!(ids(&t), ["h:shared", "h:drives", "e:"]);
    s.drives = None;
    assert!(source_nodes(&s).iter().all(|n| n.id != "h:drives"));
}

#[test]
fn headings_are_not_folders() {
    assert!(is_heading("h:shared") && is_heading("h:drives") && is_heading("e:"));
    assert!(!is_heading("s:sam/Reports") && !is_heading("e:sam"));
}
