#!/usr/bin/env python3
# Last updated: 2026-12-02T07:28:04Z
"""Live screenshots of Drive and Photos in the states of the card 170 full mockup set
(~/.cache/mockups/card170-sidemenu/full), for side-by-side comparison. Seed first: card170_seed.py.
Local: card170_shots.py URL OUTDIR  (ships itself to CT105 and pulls the shots into OUTDIR).
Shots are named live-<frame>.png after the mockup frame numbers (mock-NN.png)."""
import json, os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui
from starbase_ui import Session

# (frame, app, theme, width, height, what to open)
FRAMES = [
    ("00", "photos", "dark", 1280, 800, "cornwall"), ("01", "photos", "dark", 960, 720, "cornwall"),
    ("02", "drive", "light", 1280, 800, "lake"), ("03", "drive", "light", 960, 720, "lake"),
    ("04", "drive", "dark", 1280, 800, "lake"), ("05", "drive", "dark", 960, 720, "lake"),
    ("06", "photos", "dark", 640, 480, "drawer"), ("07", "photos", "dark", 640, 480, "drawer-end"),
    ("08", "drive", "light", 640, 480, "drawer"),
    ("09", "drive", "light", 960, 720, "home"), ("10", "drive", "light", 960, 720, "home-bob"),
    ("12", "drive", "light", 960, 720, "music"), ("13", "drive", "light", 1280, 800, "dissertation"),
    ("14", "photos", "dark", 960, 720, "loading"),
    ("11", "drive", "light", 1280, 800, "viewer"), ("15", "photos", "dark", 1280, 800, "all"),
    ("16", "drive", "light", 1280, 800, "bin"),
]


MUSIC = "ada/starbase-mounts/Music"
BOB = ("home-bob", "viewer")


def shoot(base, theme, frames, user="ada"):
    with Session(os.environ.get("BROWSER") or "chromium", base=base, theme=theme) as s:
        tg = lambda: s.snapshot("targets") or {}
        s.sign_in(user)
        for f, app, _, w, h, what in frames:
            held = []
            if what == "music":
                # Frame 12, simulated (a test server cannot have a real added folder, see card170_seed.py): the
                # Drive list reply gains an added folder, and reading that folder fails, as a dead share does.
                def unreachable(route):
                    if "folder=" in route.request.url:
                        return route.abort() if "starbase-mounts" in route.request.url else route.continue_()
                    r = route.fetch(); body = r.json()
                    body["extra_folders"] = (body.get("extra_folders") or []) + [MUSIC]
                    route.fulfill(response=r, json=body)
                s.pg.route("**/api/files*", unreachable)
            s.open("drive", path="/?test"); s.pg.set_viewport_size({"width": w, "height": h})
            s.pg.evaluate(f"localStorage.setItem('starbase_drive_dark', '{1 if theme == 'dark' else 0}')"); time.sleep(2)
            p = "photos" if app == "photos" else "drive"
            # the Photos switch is remembered across reloads: set it for every frame (04/05 were Photos)
            if what == "loading":  # frame 14: hold every Photos read from the switch on, so the loading look stays.
                # Photos reads its library once (opening a folder later asks for nothing), so it cannot be a folder.
                s.pg.route("**/api/photos**", lambda route: held.append(route))
            s.hook("home:photos", on=app == "photos"); time.sleep(3 if app == "photos" else 1)
            if what == "loading":
                assert held, f"frame {f}: Photos asked for no pictures, nothing was held (no loading look)"
            def folders_clip(f):
                c, z = tg().get(f"{p}:menu:folders"), (s.snapshot("target_sizes") or {}).get(f"{p}:menu:folders")
                assert c and z, f"frame {f}: no {p}:menu:folders target, cannot keep the click inside the tree"
                return (c[0] - z[0] / 2, c[1] - z[1] / 2 + 4, c[0] + z[0] / 2, c[1] + z[1] / 2 - 4)

            def pick_row(want):  # the user's own copy first (m: My files); never Everyone's files (e:) when the
                rows = [k for k in tg() if k.startswith(f"{p}:tree:row:") and k.endswith(want)]  # same folder is there too
                own = [k for k in rows if f"{p}:tree:row:m:" in k]
                return (own or [k for k in rows if f"{p}:tree:row:e:" not in k] or [None])[0]
            if w < 760:
                s.click_text(f"{p}:menu"); time.sleep(2)
                if what == "drawer-end":  # frame 07: the drawer scrolled to its end
                    s.pg.mouse.move(160, h - 60); s.pg.mouse.wheel(0, 3000); time.sleep(1.5)
            elif what == "uni":
                tog = next((k for k in tg() if k.startswith("drive:tree:toggle:") and k.endswith(":ada/Uni")), None)
                if tog:
                    s.click_text(tog); time.sleep(1.5)
            elif what in ("lake", "cornwall", "viewer", "dissertation", "music"):
                want = {"lake": "Lake", "cornwall": "Cornwall", "dissertation": "Uni/Year 2/Dissertation",
                        "music": MUSIC}.get(what, "Ada trip")
                row = None
                for part in ("ada", "ada/Holidays", "ada/Holidays/2019", "ada/Uni", "ada/Uni/Year 2", "bob", "bob/Bob trip", "ada/Ada trip"):
                    row = pick_row(want)
                    if row:
                        break
                    tog = next((k for k in tg() if k.startswith(f"{p}:tree:toggle:") and k.endswith(":" + part)), None)
                    if tog:  # inside the folders part: a deep toggle can sit below it (Year 2, frame 13)
                        s.click_text(tog, clip=folders_clip(f)); time.sleep(1.5)
                if not row:  # below the fold of a long tree (Drive): filter it with "Find a folder"
                    s.click_text(f"{p}:tree:find"); s.pg.keyboard.type(want.split("/")[-1], delay=40); time.sleep(1.5)
                    row = pick_row(want)
                assert row, f"frame {f}: no tree row for {want!r} (never shoot the wrong view silently)"
                # Click only inside the folders part: a row scrolled below it still has a target, and a plain click at
                # its spot landed on the views under the tree (frame 03 opened Starred, c170t 2026-12-02).
                clip = folders_clip(f)
                print("row", f, row, tg().get(row), "folders clip", [round(v) for v in clip], flush=True)
                s.click_text(row, clip=clip); time.sleep(4)

                if what in ("lake", "dissertation") and app == "drive":  # frames 02-05/13: the user's own My files copy
                    crumbs = (s.snapshot("home") or {}).get("crumbs")
                    if not crumbs or crumbs[-1] != want.split("/")[-1]:  # the first click after typing in Find can only blur it
                        s.click_text(row, clip=folders_clip(f)); time.sleep(4); crumbs = (s.snapshot("home") or {}).get("crumbs")
                    assert crumbs and crumbs[0] == "My files" and crumbs[-1] == want.split("/")[-1], \
                        f"frame {f}: crumbs {crumbs!r}: not My files > ... > {want} (wrong copy, or the click opened nothing)"
                    print("crumbs", f, crumbs, flush=True)
                sel = (s.snapshot("home.tree") or {}).get("selected") if os.environ.get("DUMP") else None
                if sel is not None:
                    print("selected", f, sel, flush=True)
            elif what == "all":
                s.click_text("photos:menu:view:all"); time.sleep(4)
            elif what == "bin":
                s.click_text("drive:menu:view:bin"); time.sleep(3)
            s.pg.mouse.move(w - 5, h - 5); time.sleep(1)
            s.shot(f"live-{f}-{theme}")
            if what == "music":  # after the shot, so a failing frame can still be looked at
                bad = (s.snapshot("home.tree") or {}).get("unreachable")
                assert bad, f"frame {f}: the added folder did not turn unreachable: {bad!r}"
            if held or what == "music":
                s.pg.unroute("**/api/photos**" if what == "loading" else "**/api/files*")
                for r in held:
                    try:
                        r.continue_()
                    except Exception:
                        pass
            print("shot", f, app, theme, w, what, flush=True)
            if os.environ.get("DUMP"):  # the tree/header state, for checking a frame without a picture
                print("tree", f, json.dumps(s.snapshot("home.tree"))[:1500], flush=True)


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    if "--remote" not in sys.argv:
        sys.exit(starbase_ui.ship_and_run(os.path.abspath(__file__), a[:1], f"/tmp/c170u-shots-{os.getpid()}", shots_to=a[1],
                                         env=f"FRAMES={os.environ.get('FRAMES', '')} DUMP={os.environ.get('DUMP', '')} BROWSER={os.environ.get('BROWSER', '')}"))
    base = a[0]
    only = os.environ.get("FRAMES", "").split(",") if os.environ.get("FRAMES") else None
    pick = [x for x in FRAMES if not only or x[0] in only]
    for theme in ("light", "dark"):
        shoot(base, theme, [x for x in pick if x[2] == theme and x[5] not in BOB])
    if any(x[5] in BOB for x in pick):  # frame 11: ada owns the server, so the view-only folder is bob's view of "Ada trip"
        shoot(base, "light", [x for x in pick if x[5] in BOB], user="bob")


if __name__ == "__main__":
    main()
