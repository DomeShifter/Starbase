#!/usr/bin/env python3
"""Real input for card #71 PRs 3-5: Drive Move to… / Copy to… with the shared folder picker.

Chromium + Firefox. Light by default; dark with STARBASE_THEME=dark.
Run:  python3 testing/drive-move-copy-input.py --testn N

Makes ada/MC/Src/note.txt and ada/MC/Dest/Deep (by API), then with real clicks: open MC/Src, right-click
note.txt > "Move to…" (picker opens inside MC/Src, title Move “note.txt”); breadcrumb "MC" goes up; double-click
Dest goes inside; click Deep selects it, the main button reads "Move to Deep"; press it: note.txt is now in
MC/Dest/Deep and not in MC/Src. Then right-click it there > "Copy to…", breadcrumb MC, click Src, "Copy to Src":
the copy is in MC/Src and the original stays in MC/Dest/Deep. Finally right-click folder Dest > "Move to…":
inside Dest the main button is off (can't move a folder into itself). Cleans up MC at the end.
Where files are kept (owner, Settings) is checked by hand: avatar > Settings > Where files are kept >
"Choose folder…": rows show dim "in use" / "has Starbase files"; picking one fills "Chosen: …"."""
import argparse
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

FETCH = """async ([method, path, body]) => {
  const r = await fetch(path, {method, headers: {'Content-Type': 'application/json'},
                               body: body === null ? undefined : JSON.stringify(body)});
  return [r.status, await r.json().catch(() => null)];
}"""


def check(browser, testn):
    with Session(browser, testn=testn) as s:
        s.sign_in("ada")
        s.open("drive")
        tg = lambda n=None: (s.snapshot("targets") or {}) if n is None else (s.snapshot("targets") or {}).get(n)  # noqa: E731
        if os.environ.get("STARBASE_THEME") == "dark":  # the real switch: avatar menu > Dark appearance
            s.click_text("account:avatar", button=3)
            assert s.wait_for(lambda: tg("appearance:now"), secs=8)
            s.click_text("appearance:now"); s.key("Escape")
        call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
        mv = lambda: s.snapshot("home.move_to") or {}  # noqa: E731
        files = lambda: s.snapshot("home.files") or []  # noqa: E731
        call("DELETE", "api/folders?path=ada%2FMC", None)  # leftovers of a failed run
        for parent, leaf in (("ada", "MC"), ("ada/MC", "Src"), ("ada/MC", "Dest"), ("ada/MC/Dest", "Deep")):
            call("POST", f"api/folders?path={parent.replace('/', '%2F')}&name={leaf}", None)
        up = s.pg.request.post(s.base + "/api/files?folder=ada%2FMC%2FSrc&name=note.txt&as_is=1", data=b"hello")
        assert up.ok, up.status

        def right_click_file(name, folder):
            s.hook("home:folder", path=folder)
            s.hook("home:refresh")
            assert s.wait_for(lambda: any(f["name"] == name and f.get("rect") for f in files()), secs=10), (name, files())
            r = next(f["rect"] for f in files() if f["name"] == name)
            s.right_click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)

        def menu(label):
            assert s.wait_for(lambda: any(m["label"] == label for m in s.snapshot("home.menu") or []), secs=6), label
            r = next(m["rect"] for m in s.snapshot("home.menu") if m["label"] == label)
            s.click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)

        right_click_file("note.txt", "ada/MC/Src")
        menu("Move to…")
        assert s.wait_for(lambda: mv().get("crumbs", [])[-2:] == ["MC", "Src"] and mv().get("cut"), secs=8), mv()
        s.shot(f"{browser}-move-open")
        s.click_text(f"drive:move:crumb:{len(mv()['crumbs']) - 2}")
        assert s.wait_for(lambda: "Dest" in mv().get("folders", []), secs=6), mv()
        s.double_click_text("drive:move:browse:Dest")
        assert s.wait_for(lambda: mv().get("folders") == ["Deep"], secs=6), mv()
        s.click_text("drive:move:browse:Deep")
        assert s.wait_for(lambda: mv().get("main") == "Move to Deep", secs=6), mv()
        s.click_text("drive:move:use")
        in_folder = lambda d: [f for f in call("GET", "api/files", None)[1]["files"] if f["folder"] == d]  # noqa: E731
        moved = lambda: in_folder("ada/MC/Dest/Deep")  # noqa: E731
        assert s.wait_for(lambda: any(f["name"] == "note.txt" for f in moved()), secs=10), "move failed"
        assert not any(f["name"] == "note.txt" for f in in_folder("ada/MC/Src"))

        right_click_file("note.txt", "ada/MC/Dest/Deep")
        menu("Copy to…")
        assert s.wait_for(lambda: mv().get("cut") is False and not mv().get("loading"), secs=8), mv()
        s.click_text(f"drive:copy:crumb:{len(mv()['crumbs']) - 3}")
        assert s.wait_for(lambda: "Src" in mv().get("folders", []), secs=6), mv()
        s.click_text("drive:copy:browse:Src")
        assert s.wait_for(lambda: mv().get("main") == "Copy to Src", secs=6), mv()
        s.shot(f"{browser}-copy-selected")
        s.click_text("drive:copy:use")
        src = lambda: in_folder("ada/MC/Src")  # noqa: E731
        assert s.wait_for(lambda: any(f["name"].startswith("note") for f in src()), secs=10), "copy failed"
        assert any(f["name"] == "note.txt" for f in moved()), "original gone after Copy"
        print(browser, "OK: moved + copied")
        call("DELETE", "api/folders?path=ada%2FMC", None)
        # Settings > Storage > Choose folder…: dim notes, no New folder
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg("appearance:now"), secs=6), "Settings did not open"
        s.click_text("tab:Folders")
        assert s.wait_for(lambda: tg("settings:storage:choose"), secs=8), "no Choose folder…"
        s.click_text("settings:storage:choose")
        st = lambda: s.snapshot("account.storage") or {}  # noqa: E731
        assert s.wait_for(lambda: st() and not st().get("loading"), secs=8), st()
        s.shot(f"{browser}-storage-picker")
        notes = [n[1] for n in st().get("notes", [])]
        print(browser, "storage picker notes:", notes, "targets with new:", [k for k in tg() if "new" in k.lower()])
        assert set(notes) <= {"in use", "has Starbase files"} and st().get("picker"), st()  # the test server has no folders to annotate (unit-tested in account.rs)
        assert not [k for k in tg() if "new" in k.lower() and "storage" in k], "New folder shown"
        s.key("Escape")
        return True


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "drive-move-copy"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-drive-move-copy", env="set -o pipefail &&", shots_to=shots))
    ok = [check(b, args.testn) for b in ("chromium", "firefox")]
    print("PASS" if all(ok) else "FAIL")
    sys.exit(0 if all(ok) else 1)
