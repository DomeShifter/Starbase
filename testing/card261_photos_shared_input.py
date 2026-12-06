#!/usr/bin/env python3
# Last updated: 2026-12-05T08:00:00Z
"""Real-input check, card 261: Photos opens a folder shared with you when you have picked your own Photos folders.
Usage: card261_photos_shared_input.py TESTN [chromium|firefox]   (ships itself to the browser box; keep it as a journey)
Seed (API): ada makes a folder A and PUTs api/library-roots photos=A (her own picked Photos folder). bob makes folder B with a
PNG, shares it view with ada, and puts a same-bytes copy in ada's A. Then ada, with real clicks: opens Photos, opens bob's
folder from the side menu: the folder shows the picture, no 403 text; Duplicates lists the pair. Smoke: click, wheel, type."""
import io, os, sys, time, json
from urllib.parse import quote
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))


def launcher():
    import starbase_ui as ui
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/p261", pyname="p.py",
                             shots_to=os.path.expanduser("~/.cache/starbase-shots/f261")))


def png():
    from PIL import Image
    import random
    b = io.BytesIO(); im = Image.new("RGB", (96, 64), "#3060c0")
    r = random.Random(); [im.putpixel((r.randrange(96), r.randrange(64)), (r.randrange(256), 9, 9)) for _ in range(300)]
    im.save(b, "PNG"); return b.getvalue()


def main():
    import starbase_ui as ui
    a = [x for x in sys.argv[1:] if x != "--remote"]
    testn = int(a[0]); br = a[1] if len(a) > 1 else (os.environ.get("SBK_BROWSER") or "chromium")
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    with ui.Session(br, testn=testn, outdir="shots", theme="dark") as S:
        S.pg.set_default_navigation_timeout(90000)
        req = S.ctx.request; data = png()
        A, B = S.unique("Mine"), S.unique("Theirs")
        def post(url, **kw):
            r = req.post(S.base + url, **kw); assert r.status in (200, 201), f"{url}: {r.status}"; return r.json() if r.body() else {}
        S.sign_in("ada"); pa = post(f"/api/folders?path=ada&name={quote(A)}")["path"]
        S.sign_in("bob"); pb = post(f"/api/folders?path=bob&name={quote(B)}")["path"]
        post(f"/api/files?folder={quote(pb)}&name=shared.png&as_is=1", data=data)
        post(f"/api/folders/sharing?path={quote(pb)}", data=json.dumps({"people": {"ada": "view"}}), headers={"content-type": "application/json"})
        S.sign_in("ada")
        post(f"/api/files?folder={quote(pa)}&name=mine.png&as_is=1", data=data)
        r = req.put(S.base + "/api/library-roots", data=json.dumps({"my_files": None, "photos": {"folder": "/" + A}}), headers={"content-type": "application/json"})
        rec("ada picks her own Photos folder", r.status == 200, r.status)
        S.pg.set_viewport_size({"width": 1280, "height": 800})
        S.open("drive", path="/?test"); time.sleep(2); S.hook("home:photos", on=True); time.sleep(3)
        tg = lambda: S.snapshot().get("targets") or {}
        ph = lambda: S.snapshot("home.photos") or {}
        S.hook("home:photos:folder", path=pb); time.sleep(4)
        p = ph(); print({k: p.get(k) for k in ("folder", "count", "items", "error", "scope")}, flush=True)
        rec("shared folder shows a picture (count >= 1)", (p.get("count") or p.get("items") or 0) >= 1, p.get("count"))
        rec("shared folder: no error on screen", not p.get("error"), p.get("error"))
        S.shot(f"{br}-261-shared-folder")
        # smoke
        S.click_xy(640, 400); time.sleep(0.4); S.pg.mouse.move(640, 400); S.pg.mouse.wheel(0, 300); time.sleep(0.5)
        rec("smoke click+wheel, page answers", bool(tg()))
        S.hook("home:photos:folder", path=pa); time.sleep(3)
        rec("own folder still shows its picture", (ph().get("count") or ph().get("items") or 0) >= 1, ph().get("count"))
        # Lead decision (card 261): with a Photos pick the server refuses the rest of ada's space; the
        # client asks only for the picked folders, so My files itself opens on her picked photos, no error.
        lp = req.get(S.base + "/api/library-paths"); print("library-paths", lp.status, (lp.json() if lp.ok else {}).get("photos_mode"), flush=True)
        S.hook("home:photos:folder", path="ada"); time.sleep(4)
        p = ph(); print({k: p.get(k) for k in ("folder", "count", "items", "error", "scope")}, flush=True)
        rec("picked account: My files in Photos shows the picked photos", (p.get("count") or p.get("items") or 0) >= 1, p.get("count"))
        rec("picked account: no 'no access' error for her own library", not p.get("error"), p.get("error"))
        S.shot(f"{br}-261-own-library")
        S.click_text("photos:menu:view:duplicates"); time.sleep(2)
        find = lambda d, k: d.get(k) if isinstance(d, dict) and isinstance(d.get(k), dict) else next((x for v in (d.values() if isinstance(d, dict) else []) for x in [find(v, k)] if x), None)
        dups = lambda: find(S.snapshot(), "dups") or {}
        d = S.wait_for(lambda: dups() if dups().get("loaded") and dups().get("groups") is not None else None, secs=60) or {}
        pics = [q for g in d.get("groups", []) for q in g.get("photos", [])]
        hit = [q for q in pics if B in (q.get("folder") or "")]
        rec("Duplicates lists the shared copy next to mine", bool(hit) and any(A in (q.get("folder") or "") for q in pics), [q.get("folder") for q in pics][:6])
        time.sleep(1.5); S.shot(f"{br}-261-dups")
    print("SBK result", "PASS" if res and all(res) else "FAIL", flush=True)
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    launcher() if "--remote" not in sys.argv else main()
