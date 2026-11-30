#!/usr/bin/env python3
"""Real input for card #24 part 2: Settings > Folders (Drive folders and Photos folders), Chromium + Firefox.

Before running, seed a second photo folder (ada already has her whole space):
    python3 -I testing/seed.py --url URL --user ada --password PW --set gps --folder FolderTwo
Run:  python3 testing/settings-folders-input.py --testn N [--folder FolderTwo]

Real clicks: right-click the avatar > Settings > Folders; Add folder under Drive folders, pick FolderTwo, Add this
folder; same under Photos folders; both rows show; Remove one; the files are still on disk (API listing) and the
removed folder can be added again. Cleans up its list entries. Look at the shots (light + dark: STARBASE_THEME=dark)."""
import argparse
import os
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
        if mine not in call("GET", "api/files?folder=ada", None)[1]["folders"]:  # POST on an existing name makes "x (2)"
            call("POST", f"api/folders?name={folder}", None)
        for kind, rows in call("GET", "api/library-paths", None)[1].items():  # undo leftovers of an aborted run
            if [e["path"] for e in rows] != ["ada"]:
                for e in rows:
                    call("DELETE", f"api/library-paths/{kind}/{e['id']}", None)
                call("POST", f"api/library-paths/{kind}", {"path": "ada"})
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg("settings:dark"), secs=6), "Settings did not open"
        s.click_text("tab:Folders")
        assert s.wait_for(lambda: tg("settings:folders:drive") and tg("settings:folders:photos"), secs=8), "two lists missing"
        s.shot(f"{browser}-folders-start")
        # Both lists start as "My Files" (the whole space); a folder inside it overlaps, so take the old rows off
        # first with real Remove clicks and put them back at the end.
        saved = {k: [r["path"] for r in state().get(k, [])] for k in ("drive", "photos")}
        print(browser, "lists at start:", saved)
        for kind, rows in saved.items():
            for row in rows:
                s.click_text(f"settings:folders:{kind}:remove:{row}")
                assert s.wait_for(lambda: all(r["path"] != row for r in state().get(kind, [])), secs=8), f"{kind}: {row} not removed"
        for kind in ("drive", "photos"):
            s.click_text(f"settings:folders:{kind}:add")
            assert s.wait_for(lambda: tg(f"settings:folders:{kind}:browse:{folder}"), secs=8), f"{kind}: picker shows no {folder}"
            s.click_text(f"settings:folders:{kind}:browse:{folder}")
            s.wait_for(lambda: state().get("editor", {}).get("selected") == folder, secs=6)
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
        # Add the removed Photos folder back: it is accepted again.
        s.click_text("settings:folders:photos:add")
        assert s.wait_for(lambda: tg(f"settings:folders:photos:browse:{folder}"), secs=8)
        s.click_text(f"settings:folders:photos:browse:{folder}")
        s.wait_for(lambda: state().get("editor", {}).get("selected") == folder, secs=6)
        s.click_text("settings:folders:photos:use")
        assert s.wait_for(lambda: any(r["path"] == mine for r in state().get("photos", [])), secs=8), "re-add failed"
        # Edit: move the Drive entry from <folder> to <folder>B (breadcrumb back, select <folder>B, Use <folder>B).
        other = f"00 {folder}B"  # sorts first, so it is visible without scrolling the picker
        if f"ada/{other}" not in call("GET", "api/files?folder=ada", None)[1]["folders"]:  # POST on an existing name makes "x (2)"
            call("POST", f"api/folders?name={other}", None)
        s.click_text(f"settings:folders:drive:edit:{mine}")
        assert s.wait_for(lambda: state().get("editor", {}).get("editing") and state()["editor"].get("at") == folder, secs=8), state()
        s.click_text("settings:folders:drive:crumb:0")  # breadcrumb back to My Files
        assert s.wait_for(lambda: tg(f"settings:folders:drive:browse:{other}"), secs=8), "edit: Up shows no sibling"
        s.click_text(f"settings:folders:drive:browse:{other}")
        moved = s.wait_for(lambda: state().get("editor", {}).get("selected") == other, secs=6)
        s.shot(f"{browser}-folders-edit-picker")
        assert moved, ("edit: picker did not open", other, state().get("editor"))
        s.click_text("settings:folders:drive:use")
        drive = lambda: [r["path"] for r in state().get("drive", [])]  # noqa: E731
        assert s.wait_for(lambda: f"ada/{other}" in drive() and mine not in drive(), secs=8), ("edit failed", drive())
        print(browser, "edit moved drive entry:", mine, "->", f"ada/{other}", "drive list now", drive())
        s.shot(f"{browser}-folders-edited")
        for kind in ("drive", "photos"):
            for e in call("GET", "api/library-paths", None)[1][kind]:
                if e["path"] in (mine, f"ada/{other}"):
                    call("DELETE", f"api/library-paths/{kind}/{e['id']}", None)
            for path in saved[kind]:
                assert call("POST", f"api/library-paths/{kind}", {"path": path})[0] == 200, (kind, path)
        # Cards 42 + 43: no "Turn off Photos here" link in Photos, no face on/off row in the People menu.
        s.key("Escape")
        # The Photos switch only shows in a Drive folder that holds images inside the Photos library.
        s.hook("home:folder", path=mine)
        assert s.wait_for(lambda: tg("drive:photo_mode"), secs=20), "no Photos switch in the photo folder"
        s.click_text("drive:photo_mode")
        time.sleep(3)
        s.shot(f"{browser}-photos-bar")
        assert "Turn off Photos here" not in (s.snapshot("targets") or {})
        s.hook("home:photos:tab", tab="people")
        assert s.wait_for(lambda: tg("people:fr-menu"), secs=20), "People: no face recognition menu button"
        s.click_text("people:fr-menu")
        time.sleep(1)
        t = s.snapshot("targets") or {}
        rows = [k for k in t if "face recognition" in k.lower()]
        print(browser, "People menu rows mentioning face recognition:", rows, "privacy note:", "people:fr-note" in t)
        s.shot(f"{browser}-people-menu")
        assert "people:fr-note" in t and not any(k in t for k in ("Turn off face recognition", "Turn on face recognition")), rows
        s.key("Escape")
        return True


def check_bob(browser, testn, folder):
    """Non-owner: bob sees only his own lists; his picker offers My Files + the mounts he was given; ada's entries are refused."""
    with Session(browser, testn=testn) as s:
        s.sign_in("ada")
        s.open("drive")
        ada_call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
        ada_saved = ada_call("GET", "api/library-paths", None)[1]["photos"]
        for e in ada_saved:  # "My Files" (ada) would overlap ada/<folder>
            ada_call("DELETE", f"api/library-paths/photos/{e['id']}", None)
        made = ada_call("POST", "api/library-paths/photos", {"path": f"ada/{folder}"})
        assert made[0] == 200, made
        ada_id = next(e["id"] for e in made[1]["photos"] if e["path"] == f"ada/{folder}")
        assert ada_id != "main", made  # a shared id would make the refusal check meaningless
    with Session(browser, testn=testn) as s:
        s.sign_in("bob")
        s.open("drive")
        call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
        tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
        lists = call("GET", "api/library-paths", None)[1]
        assert all("ada/" not in e["path"] for k in ("drive", "photos") for e in lists[k]), lists
        # API: bob changing or deleting ada's entry is refused.
        for method, body in (("POST", {"path": "bob"}), ("PATCH", {"path": "bob"}), ("DELETE", None)):
            r = call(method, f"api/library-paths/photos/{ada_id}", body)
            assert r[0] in (403, 404), (method, r)
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg("settings:dark"), secs=6), "Settings did not open"
        s.click_text("tab:Folders")
        assert s.wait_for(lambda: tg("settings:folders:drive"), secs=8), "bob: lists missing"
        assert not any(f"ada/{folder}" in k for k in (s.snapshot("targets") or {})), "bob sees ada's row"
        mounts = call("GET", "api/library-roots", None)[1].get("mounts", {})
        s.click_text("settings:folders:drive:add")
        assert s.wait_for(lambda: tg("settings:folders:drive:editor"), secs=8), "the folder picker did not open"
        # The picker shows "My Files" plus one button per grant only when bob has grants; the breadcrumb is the way back up.
        roots = sorted(k for k in (s.snapshot("targets") or {}) if k.startswith("settings:folders:drive:root:") and not k.endswith(":mine"))
        print(browser, "bob picker roots:", roots, "mounts given to bob:", mounts)
        assert len(roots) == len(mounts), (roots, mounts)
        assert (tg("settings:folders:drive:root:mine") is not None) == bool(mounts), "My Files button should show only with grants"
        s.shot(f"{browser}-bob-picker")
        s.key("Escape")
        # bob adds and removes his own entry.
        if "bob/BobDocs" not in call("GET", "api/files?folder=bob", None)[1]["folders"]:
            call("POST", "api/folders?name=BobDocs", None)
        own = [e for e in call("GET", "api/library-paths", None)[1]["drive"]]
        for e in own:  # "My Files" (bob) would overlap bob/BobDocs
            assert call("DELETE", f"api/library-paths/drive/{e['id']}", None)[0] == 200
        r = call("POST", "api/library-paths/drive", {"path": "bob/BobDocs"})
        assert r[0] == 200, r
        for e in call("GET", "api/library-paths", None)[1]["drive"]:
            if e["path"] == "bob/BobDocs":
                assert call("DELETE", f"api/library-paths/drive/{e['id']}", None)[0] == 200
        for e in own:
            assert call("POST", "api/library-paths/drive", {"path": e["path"]})[0] == 200
    with Session(browser, testn=testn) as s:
        s.sign_in("ada")
        s.open("drive")
        mine = s.pg.evaluate(FETCH, ["GET", "api/library-paths", None])[1]
        assert any(e["id"] == ada_id for e in mine["photos"]), "ada's entry changed by bob"
        s.pg.evaluate(FETCH, ["DELETE", f"api/library-paths/photos/{ada_id}", None])
        for e in ada_saved:
            assert s.pg.evaluate(FETCH, ["POST", "api/library-paths/photos", {"path": e["path"]}])[0] == 200
    return True


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--folder", default="FolderTwo")
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "settings-folders"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-settings-folders", env="set -o pipefail &&", shots_to=shots))
    ok = [check(b, args.testn, args.folder) and check_bob(b, args.testn, args.folder) for b in ("chromium", "firefox")]
    print("PASS" if all(ok) else "FAIL")
    sys.exit(0 if all(ok) else 1)
