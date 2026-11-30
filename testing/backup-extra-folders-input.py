#!/usr/bin/env python3
# Last updated: 2026-11-30T08:23:15Z
"""Real-input check of Settings > Backups > Extra folders (card 119). NOT RUN YET (verify helper next).
Run:  backup-extra-folders-input.py http://<host>:<port> --browser chromium|firefox [--user OWNER]
Setup (test server): an owner account; mounts.json with one grant per kind, e.g. a bind mount of a local dir at
<owner>/starbase-mounts/Local and, if the box can, a cifs/nfs mount at <owner>/starbase-mounts/Share
(without a real network share, only the "local" row can be checked; the network default is covered by unit tests).
Steps and expectations (targets from house::target, state from the test hook's account.backupFolders):
 1. account:backups opens Settings > Backups; an "Extra folders" section lists "<owner> › Local" with its switch on
    and the grey line "Included in Starbase's backup" (backupFolders[i].included true, why "local").
    A cifs/nfs row shows the switch off and "Not included: on a network share, which keeps its own snapshots".
 2. Click the switch target backups:folder:<owner>/starbase-mounts/Local -> message "That folder is now left out of
    the backups."; after the reload included false, why "owner", grey line "Not included in Starbase's backup".
 3. Click it again -> "That folder is now in the backups."; included true, why "owner".
 4. Close and reopen Settings > Backups: the state is kept. A non-owner never sees the Backups tab.
 5. (Optional) Back up now with Local off: GET /api/backup last.folders lists it with included false.
Screenshot: <browser>-bxf-1-section (light)."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def main():
    a = sys.argv[1:]
    base = a[0]
    br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    user = a[a.index("--user") + 1] if "--user" in a else "ada"
    res = []

    def rec(n, ok, d=""):
        res.append(ok)
        print(("PASS " if ok else "FAIL ") + n, d, flush=True)

    S = ui.Session(br, base=base)
    S.sign_in(user)
    S.open("drive")
    S.hook("account:backups")
    time.sleep(2)
    folders = lambda: ui.dig(S.snapshot(), "account", "backupFolders", default=None) or []
    S.wait_for(lambda: len(folders()) > 0, secs=30)
    fs = folders()
    rec("section lists extra folders", len(fs) > 0, fs)
    local = next((f for f in fs if f["name"] == "Local"), None)
    rec("local folder included by default", bool(local) and local["included"] and local["why"] == "local", local)
    rec("grey line shown", S.wait_text("Included in Starbase's backup"))
    if any(f.get("network") for f in fs):
        rec("network share off by default", S.wait_text("Not included: on a network share, which keeps its own snapshots"))
    S.pg.screenshot(path=f"shots/{br}-bxf-1-section.png")
    if local:
        target = f"backups:folder:{local['path']}"
        for want, msg in [(False, "left out of the backups"), (True, "now in the backups")]:
            S.hook(target)  # clicks the switch through the test hook's target
            rec(f"switch -> {want} message", S.wait_text(msg))
            ok = S.wait_for(lambda: any(f["path"] == local["path"] and f["included"] == want and f["why"] == "owner" for f in folders()), secs=15)
            rec(f"state included={want} why=owner", bool(ok), folders())
    S.close()
    sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main()
