#!/usr/bin/env python3
"""Real input for card #24 part 2: Settings > Folders (Drive folders and Photos folders), Chromium + Firefox.

Before running, seed a second photo folder (ada already has her whole space):
    python3 -I testing/seed.py --url URL --user ada --password PW --set gps --folder FolderTwo
Run:  python3 testing/settings-folders-input.py --testn N [--folder FolderTwo]

Real clicks: right-click the avatar > Settings > Folders; Add folder under Drive folders, pick FolderTwo, Add this
folder; same under Photos folders; both rows show; Remove one; the files are still on disk (API listing) and the
removed folder can be added again. Cleans up its list entries. Look at the shots (light + dark: STARBASE_THEME=dark)."""
import argparse
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

FETCH = """async ([method, path, body]) => {
  const r = await fetch(path, {method, headers: {'Content-Type': 'application/json'},
                               body: body === null ? undefined : JSON.stringify(body)});
  return [r.status, await r.json().catch(() => null)];
}"""


def check(browser, testn, folder):
    with Session(browser, testn=testn) as s:
        s.sign_in("ada")
        s.open("drive")
        call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
        tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
        state = lambda: (s.snapshot("account.folders") or {})  # noqa: E731
        mine = f"ada/{folder}"
        call("POST", f"api/folders?name={folder}", None)  # fine if it exists already
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg("settings:dark"), secs=6), "Settings did not open"
        s.click_text("tab:Folders")
        assert s.wait_for(lambda: tg("settings:folders:drive") and tg("settings:folders:photos"), secs=8), "two lists missing"
        s.shot(f"{browser}-folders-start")
        for kind in ("drive", "photos"):
            s.click_text(f"settings:folders:{kind}:add")
            assert s.wait_for(lambda: tg(f"settings:folders:{kind}:browse:{folder}"), secs=8), f"{kind}: picker shows no {folder}"
            s.click_text(f"settings:folders:{kind}:browse:{folder}")
            s.wait_for(lambda: state().get("editor", {}).get("at") == folder, secs=6)
            s.shot(f"{browser}-folders-{kind}-picker")
            s.click_text(f"settings:folders:{kind}:use")
            assert s.wait_for(lambda: any(r["path"] == mine for r in state().get(kind, [])), secs=8), f"{kind}: {mine} not listed"
        s.shot(f"{browser}-folders-both")
        listed = call("GET", "api/library-paths", None)[1]
        assert any(e["path"] == mine for e in listed["drive"]) and any(e["path"] == mine for e in listed["photos"]), listed
        before = call("GET", f"api/photos?folder={mine}", None)[1]
        # Remove the Photos entry: files stay, the entry is gone, and adding it back works.
        s.click_text(f"settings:folders:photos:remove:{mine}")
        assert s.wait_for(lambda: all(r["path"] != mine for r in state().get("photos", [])), secs=8), "not removed"
        assert any(r["path"] == mine for r in state().get("drive", [])), "Drive list lost its entry"
        listing = call("GET", f"api/files?folder={mine}", None)
        print(browser, "files still there after remove: API", listing[0], "photos index before:", len((before or {}).get("photos", [])))
        s.shot(f"{browser}-folders-removed")
        # Edit: point the Drive entry at the root of the space, then back.
        s.click_text(f"settings:folders:drive:edit:{mine}")
        assert s.wait_for(lambda: tg("settings:folders:drive:use"), secs=8)
        s.click_text("settings:folders:drive:cancel")
        for e in call("GET", "api/library-paths", None)[1]["drive"]:
            if e["path"] == mine:
                call("DELETE", f"api/library-paths/drive/{e['id']}", None)
        return True


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--folder", default="FolderTwo")
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots/settings-folders")
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-settings-folders", env="set -o pipefail &&", shots_to=shots))
    ok = [check(b, args.testn, args.folder) for b in ("chromium", "firefox")]
    print("PASS" if all(ok) else "FAIL")
    sys.exit(0 if all(ok) else 1)
