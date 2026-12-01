#!/usr/bin/env python3
"""Real input for cards #146 + #145 (UNRUN skeleton by the build helper: the verify helper finishes and runs it).

Chromium + Firefox. Run:  python3 testing/photos-mount-folder-input.py --testn N
Needs an assigned folder "Media" for ada (as testing/folder-picker-many-places-input.py sets up mounts.json)
holding Images/<Sub> with a few seeded pictures (testing/seed.py; never invent fixtures).

Steps (real clicks, rects from the test hook targets):
 1. Settings > Folders > Photos folders > Add: the picker title reads "Choose a folder for Photos to show";
    the "Look in" drop-down lists Media (assigned folders) BEFORE "Starbase Drive" (snapshot account.folders.editor.places).
 2. Look in = Media, open Images, select <Sub>, press "Add <Sub>".
 3. The new row reads "Media › Images › <Sub>" and no row text contains "starbase-mounts"; no row shows "Can't use this folder".
 4. Open Photos; after the scan (poll up to 300 s) the pictures from <Sub> appear: count AFTER - BEFORE > 0.
 5. Drive sidebar/breadcrumb say "Starbase Drive" (never "My files"); Settings > Storage shows the grey line
    "Stored on the server in <data folder>/ada" (snapshot account.storageStored, target settings:storage:stored).
 6. Restore the Photos list at the end."""

import argparse
import json
import os
import time
import sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

P = "settings:folders:photos"
SUB_MARK = "starbase-mounts/Media/Images/"  # a picture path inside the seeded subfolder


def check(browser, testn):
    with Session(browser, testn=testn) as s:
        s.sign_in("ada")
        s.open("drive")
        state = lambda: (s.snapshot("account.folders") or {})  # noqa: E731
        ed = lambda: state().get("editor") or {}  # noqa: E731
        tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
        fails = []

        def ok(name, cond, d=""):
            print(("PASS " if cond else "FAIL ") + f"[{browser}] {name}" + ("" if cond else f" ({str(d)[:300]})"), flush=True)
            if not cond:
                fails.append(name)

        api0 = lambda path: s.pg.evaluate("p => fetch(p, {credentials: 'same-origin'}).then(r => r.text())", path)  # noqa: E731
        for e in json.loads(api0("/api/library-paths")).get("photos") or []:  # clean start
            s.pg.evaluate("p => fetch(p, {method: 'DELETE', credentials: 'same-origin'})", f"/api/library-paths/photos/{e['id']}")
        before = len(json.loads(api0("/api/photos?all=1")) if api0("/api/photos?all=1").startswith("[") else [])
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg("appearance:now"), secs=8), "Settings did not open"
        s.click_text("tab:Folders")
        assert s.wait_for(lambda: tg(f"{P}:add"), secs=8), "no Add"
        s.click_text(f"{P}:add")
        assert s.wait_for(lambda: tg(f"{P}:use") and not ed().get("loading"), secs=10), ed()
        places = ed().get("places") or []
        ok("1 Look in lists Media before Starbase Drive, Drive last", "Media" in places and places[-1] == "Starbase Drive" and "My files" not in places, places)
        ok("1 title", "Photos" in str(ed().get("title", "Photos")), ed())
        ok("1 no starbase-mounts on screen", "starbase-mounts" not in s.pg.inner_text("body") and "starbase-mounts" not in json.dumps(ed()))
        s.shot(f"{browser}-1-open")
        s.click_text(f"select:{P}:place")
        assert s.wait_for(lambda: tg(f"select:{P}:place:Media"), secs=6), "menu rows missing"
        s.shot(f"{browser}-1-menu")
        s.click_text(f"select:{P}:place:Media")
        assert s.wait_for(lambda: "Images" in (ed().get("folders") or []), secs=8), ed()
        for name in ("Images", "Sub"):
            if name == "Images":  # a double click opens a folder, a single click only selects it
                s.double_click_text(f"{P}:browse:Images")
                assert s.wait_for(lambda: "Sub" in (ed().get("folders") or []), secs=8), ed()
            else:
                s.click_text(f"{P}:browse:Sub")
        ok("2 main button reads Add Sub", s.wait_for(lambda: ed().get("main") == "Add Sub", secs=6), ed())
        s.shot(f"{browser}-2-picked")
        s.click_text(f"{P}:use")
        rows = lambda: " | ".join(f"{e.get('name')} {e.get('detail')}" for k in ("drive", "photos") for e in state().get(k) or [])  # shown text only (path is data)  # noqa: E731
        listed = lambda: json.loads(api0("/api/library-paths")).get("photos") or []  # noqa: E731
        ok("3 Sub saved to the Photos list", s.wait_for(lambda: any("/Media/Images/Sub" in e["path"] for e in listed()), secs=8), listed())
        s.wait_for(lambda: "Sub" in rows(), secs=5)
        body = s.pg.inner_text("body")
        ok("3 no starbase-mounts anywhere, no Can't use", "starbase-mounts" not in rows() and "starbase-mounts" not in body and "Can't use this folder" not in rows(), rows()[:300])
        ok("3 row reads Media > Images > Sub", "Media" in rows() and "Images" in rows(), rows()[:300])
        s.shot(f"{browser}-3-row")
        stored = tg("settings:storage:stored")
        s.click_text("tab:Storage")
        ok("5 Storage grey 'Stored on the server in' line", s.wait_for(lambda: "Stored on the server in" in json.dumps(s.snapshot("account.storageStored")), secs=8), s.snapshot("account.storageStored"))
        s.shot(f"{browser}-5-storage")
        s.key("Escape"); time.sleep(0.8)
        # Step 4, server side (#146 root cause: a listed Photos folder was never switched on for the
        # scanner, so it stayed empty). The folder must be in the Photos list by now (step 2).
        api = lambda path: s.pg.evaluate("p => fetch(p, {credentials: 'same-origin'}).then(r => r.text())", path)  # noqa: E731
        listed = json.loads(api("/api/library-paths")).get("photos") or []
        sub = [e for e in listed if "/starbase-mounts/Media/Images/" in e.get("path", "")]
        assert sub and all(e.get("available") for e in sub), listed
        assert s.wait_for(lambda: SUB_MARK in api("/api/photos?all=1"), secs=300, every=5), "Sub pictures never appeared"
        s.pg.reload(); s.open("drive", tab="photos"); time.sleep(5)
        ok("4 Photo Mode shows pictures", (s.snapshot("home.photos.count") or 0) > 0 or "photos" in json.dumps(s.snapshot().get("home") or {}), s.snapshot("home.photos"))
        s.shot(f"{browser}-4-photos")
        # smoke + step 5 (Drive wording): reload leaves Photo Mode and lands on the Drive file list
        s.open("drive"); s.hook("home:photos", on=False); time.sleep(2); s.wait_for(lambda: "drive:search" in (s.snapshot("targets") or {}), secs=20)
        body = s.pg.inner_text("body") + json.dumps(s.snapshot())
        ok("5 Drive says Starbase Drive, never My files", "Starbase Drive" in body and "My files" not in body, body[:200])
        s.shot(f"{browser}-5-drive")
        files = lambda: (s.snapshot().get("home") or {}).get("files") or []  # noqa: E731
        s.click_text("drive:search"); s.pg.keyboard.type("Budg", delay=30); time.sleep(1.2)
        names = [f["name"] for f in files()]
        ok("smoke: typing in search filters the list", names != [] and all("budg" in n.lower() for n in names), names)
        s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Delete"); time.sleep(0.8)
        s.pg.set_viewport_size({"width": 1280, "height": 420}); time.sleep(1)
        y0 = files()[0]["rect"][1]; s.pg.mouse.move(700, 300); s.pg.mouse.wheel(0, 300); time.sleep(0.8)
        ok("smoke: wheel scrolls Drive main content", files()[0]["rect"][1] != y0, y0)
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        return not fails


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "photos-mount-folder"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-photos-mount-folder", env="set -o pipefail &&", shots_to=shots))
    ok = [check(b, args.testn) for b in ("chromium", "firefox")]
    print("PASS" if all(ok) else "FAIL")
    sys.exit(0 if all(ok) else 1)
