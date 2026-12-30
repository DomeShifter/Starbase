//! Card 702: what to do about a folder Starbase may not use, in words for the person who installed
//! it and has only their Docker command. Said by the start check (start_check.rs) and by turning
//! accounts on (spaces_turn_on.rs).

use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

/// The user and group Starbase runs as.
pub(crate) fn me() -> (u32, u32) {
    // SAFETY: both only read this process's own numbers and can't fail.
    unsafe { (libc::geteuid(), libc::getegid()) }
}

fn id_maps() -> (String, String) {
    let map = |file: &str| fs::read_to_string(file).unwrap_or_default();
    (map("/proc/self/uid_map"), map("/proc/self/gid_map"))
}

/// How to give `at` (a folder or file) to the user Starbase runs as.
pub(crate) fn give_it(at: &Path) -> String {
    let (users, groups) = id_maps();
    chown_line(me(), &on_the_machine(at), &users, &groups)
}

/// What `at` is on the machine itself: inside a container a connected folder has another path than
/// the one it is kept in.
fn on_the_machine(at: &Path) -> String {
    let real = at.ancestors().find_map(|a| Some(fs::canonicalize(a).ok()?.join(at.strip_prefix(a).ok()?))).unwrap_or_else(|| at.to_path_buf());
    called(&real, crate::mounts::container_place(&real).as_deref())
}

/// `connected`: the place in the container where the folder from outside is that `at` lies in.
pub(crate) fn called(at: &Path, connected: Option<&Path>) -> String {
    let Some(place) = connected else { return at.display().to_string() };
    let here = format!("the folder you connected at {0} (the part before :{0} in your Docker command or Compose file)", place.display());
    match at.strip_prefix(place) {
        Ok(rest) if !rest.as_os_str().is_empty() => format!("\"{}\" inside {here}", rest.display()),
        _ => here,
    }
}

/// The number of a user or group outside, where it is another one: rootless Docker and unprivileged
/// Proxmox containers shift them. The kernel says how (lines of: first inside, first outside, how many).
fn outside(id: u32, map: &str) -> u64 {
    map.lines()
        .find_map(|line| {
            let n: Vec<u64> = line.split_whitespace().filter_map(|w| w.parse().ok()).collect();
            let [inside, out, count] = n[..] else { return None };
            let at = u64::from(id).checked_sub(inside)?;
            (at < count).then_some(out + at)
        })
        .unwrap_or(id.into())
}

fn shifted((user, group): (u32, u32), users: &str, groups: &str) -> bool {
    (outside(user, users), outside(group, groups)) != (user.into(), group.into())
}

pub(crate) fn chown_line(me: (u32, u32), folder: &str, users: &str, groups: &str) -> String {
    let (user, group) = me;
    if !shifted(me, users, groups) {
        return format!(
            " Give it to the user Starbase runs as, {user}:{group}: on the machine itself, as root, run chown -R {user}:{group} on {folder}."
        );
    }
    let (u, g) = (outside(user, users), outside(group, groups));
    format!(
        " Give it to the user Starbase runs as, which has two numbers here. On the machine itself (with rootless Docker, or the Proxmox host), as root: run chown -R {u}:{g} on {folder}. Inside a Proxmox container that Docker runs in: run chown -R {user}:{group} on it."
    )
}

/// What to do when a folder isn't there and can't be made: connect one at `place`, or without
/// Docker make `folder`. What it would be made in is the machine's own and is never given away.
pub(crate) fn connect(place: &Path, folder: &Path) -> String {
    let (user, group) = me();
    format!(
        " Connect a folder of the machine at {0}: -v /your/folder:{0} in your Docker command, a line under volumes with Compose, a Path on Unraid; then make the container again. Without Docker: make the folder {1}. It must belong to the user Starbase runs as, {user}:{group}.",
        place.display(),
        folder.display()
    )
}

/// Why `at` can't be used (`e`: what the system answered) and what to do. `whole` = the folder to
/// give to Starbase, `at` or one it lies in.
pub(crate) fn mend(at: &Path, whole: &Path, e: &io::Error) -> String {
    let facts = fs::metadata(at).ok().map(|m| (m.uid(), m.gid(), m.mode(), m.is_dir()));
    let (users, groups) = id_maps();
    let closed = if at.is_dir() { at } else { at.parent().unwrap_or(at) };
    mend_line(facts, e.kind(), [&on_the_machine(whole), &on_the_machine(closed)], me(), &users, &groups)
}

/// `facts`: owner, group, rights and whether it is a folder. The folders: the one to give to Starbase
/// and the one to open up.
pub(crate) fn mend_line(
    facts: Option<(u32, u32, u32, bool)>,
    kind: io::ErrorKind,
    [folder, closed]: [&str; 2],
    me: (u32, u32),
    users: &str,
    groups: &str,
) -> String {
    match kind {
        io::ErrorKind::ReadOnlyFilesystem => {
            return " It is connected read-only: take \":ro\" (or read_only) out of its line in your Docker command or Compose file and make the container again. If there is none, the disk went read-only by itself after an error: look in the machine's own log.".into();
        }
        io::ErrorKind::PermissionDenied => {}
        _ => return String::new(),
    }
    let Some((uid, gid, mode, dir)) = facts else { return chown_line(me, folder, users, groups) };
    let needs = if dir { 0o700 } else { 0o600 };
    if uid == me.0 && mode & needs != needs {
        return format!(" It belongs to the right user, and its rights are closed: on the machine itself, as root, run chmod -R u+rwX on {closed}.");
    }
    if uid == me.0 || me.0 == 0 {
        let why = if uid == me.0 { "The owner is right" } else { "Starbase runs as root" };
        return format!(
            " {why}, so something else forbids it: the access rules of the NAS it is on (allow user {}:{} there), or SELinux (put :Z at the end of its -v or volumes line).",
            me.0, me.1
        );
    }
    let give = chown_line(me, folder, users, groups);
    if shifted(me, users, groups) {
        return give;
    }
    let belongs = format!(" It belongs to user {uid}:{gid}, and Starbase runs as {}:{}.{give}", me.0, me.1);
    if uid == 0 {
        return belongs;
    }
    format!(
        "{belongs} Or start Starbase as {uid}:{gid} (Docker: --user {uid}:{gid}, Compose: user: \"{uid}:{gid}\"); /cache and /backups must then belong to {uid}:{gid} too."
    )
}

/// The place in the container where the folder from outside is that `real` lies in, of `mounts`
/// (every mounted place). None when it is on the container's own disk.
pub(crate) fn nearest<'a>(real: &Path, mounts: impl Iterator<Item = &'a PathBuf>) -> Option<PathBuf> {
    mounts.filter(|m| real.starts_with(m) && m.parent().is_some()).max_by_key(|m| m.components().count()).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Docker without root and Proxmox containers: the same user has another number outside.
    #[test]
    fn the_number_for_chown_is_the_one_outside() {
        let same = "         0          0 4294967295\n";
        let plain = chown_line((1000, 100), "/srv/x", same, same);
        assert!(plain.contains("chown -R 1000:100 on /srv/x.") && !plain.contains("Proxmox"), "{plain}");
        assert_eq!(chown_line((1000, 100), "/srv/x", "", "what"), plain, "a map that can't be read");
        let lxc = "0 100000 65536\n";
        let said = chown_line((1000, 100), "/srv/x", lxc, lxc);
        let (host, inside) = (said.find("chown -R 101000:100100 on /srv/x").unwrap(), said.find("chown -R 1000:100 ").unwrap());
        assert!(said.find("On the machine itself").unwrap() < host && host < said.find("Inside a Proxmox container").unwrap(), "{said}");
        assert!(said.find("Inside a Proxmox container").unwrap() < inside, "{said}");
        let rootless = "0 1000 1\n1 100000 65536\n";
        assert!(chown_line((0, 0), "x", rootless, rootless).contains("chown -R 1000:1000 "));
        assert!(chown_line((1000, 100), "x", rootless, rootless).contains("chown -R 100999:100099 "));
    }

    /// The command runs on the machine itself, where the container's paths mean nothing.
    #[test]
    fn the_folder_is_named_as_the_machine_knows_it() {
        let mounts = ["/", "/data", "/data/films", "/database"].map(PathBuf::from);
        let at = |p: &str| called(Path::new(p), nearest(Path::new(p), mounts.iter()).as_deref());
        let data = "the folder you connected at /data (the part before :/data in your Docker command or Compose file)";
        assert_eq!(at("/data"), data);
        assert_eq!(at("/data/.starsheets"), format!("\".starsheets\" inside {data}"));
        assert!(at("/data/films/a/b").starts_with("\"a/b\" inside the folder you connected at /data/films ("));
        assert_eq!(at("/srv/x"), "/srv/x", "the container's own disk, or no container");
    }

    #[test]
    fn what_to_do_fits_the_reason() {
        use io::ErrorKind::{PermissionDenied as Denied, ReadOnlyFilesystem, StorageFull};
        let me = (1000, 1000);
        let say = |facts, kind| mend_line(facts, kind, ["/srv/x", "/srv/x/in"], me, "", "");
        let other = say(Some((99, 100, 0o40755, true)), Denied);
        for w in [
            "belongs to user 99:100",
            "runs as 1000:1000",
            "chown -R 1000:1000 on /srv/x",
            "--user 99:100",
            "user: \"99:100\"",
            "/cache and /backups must then belong to 99:100",
        ] {
            assert!(other.contains(w), "{w}: {other}");
        }
        let roots = say(Some((0, 0, 0o40755, true)), Denied);
        assert!(roots.contains("chown -R") && !roots.contains("--user"), "never as root: {roots}");
        let closed = say(Some((1000, 1000, 0o40555, true)), Denied);
        assert!(closed.contains("chmod -R u+rwX on /srv/x/in.") && !closed.contains("chown"), "{closed}");
        assert!(say(Some((1000, 1000, 0o100000, false)), Denied).contains("chmod"));
        for (facts, who) in [((1000, 1000, 0o40755, true), me), ((1000, 1000, 0o100644, false), me), ((5, 5, 0o40755, true), (0, 0))] {
            let nas = mend_line(Some(facts), Denied, ["/srv/x", "/srv/x"], who, "", "");
            assert!(nas.contains("NAS") && nas.contains(":Z") && !nas.contains("chown"), "{nas}");
        }
        let lxc = "0 100000 65536\n";
        let shifted = mend_line(Some((0, 0, 0o40755, true)), Denied, ["/srv/x", "/srv/x"], me, lxc, lxc);
        assert!(shifted.contains("chown -R 101000:101000") && !shifted.contains("--user") && !shifted.contains("belongs to user"), "{shifted}");
        assert!(say(None, Denied).contains("chown -R 1000:1000"));
        assert!(say(None, ReadOnlyFilesystem).contains("\":ro\""));
        assert_eq!(say(None, StorageFull), "");
    }
}
