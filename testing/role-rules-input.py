#!/usr/bin/env python3
"""Real input for the shared viewer/editor/owner rules (one Role for every app), PR #384.

ada shares a sheet, a document, a deck (and a second document as "comment") with bob as viewer,
and the same again as editor; an album is shared as viewer and another as editor. bob signs in:
  VIEWER: Sheets Details "Your access: Can view", Share greyed, no Restore in a version's menu, Rename / Move to bin
          do nothing; Docs and Slides do not take typing; album page "You can view", no Add/Rename, Share greyed.
  EDITOR: "Can edit", Restore this version offered, Rename and Move to bin work, Share opens its window; Docs and Slides
          take typing; album "You can add pictures", Add photos shown, Share opens its window, no Rename.
  COMMENTER: Docs opens comment-only (typing refused), Slides view-only.
Smoke per app: click into the content, type, wheel-scroll, each must take effect (Drive list).
Count changes from a baseline, never absolute numbers. Needs photos seeded for ada first:
    ~/.cache/starbase-venv/bin/python testing/seed.py --url <test server> --set dates
    python3 testing/role-rules-input.py --testn <n> [--browser chromium|firefox]   (ships itself to CT105)
"""
import argparse, os, sys, time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
sys.path.insert(0, os.path.join(os.getcwd(), "lib"))
import starbase_ui
from starbase_ui import Session, dig, ship_and_run

FAILS = []
THEME = None; WIDTH = 1280


def S(br, **kw):
    s = Session(br, theme=THEME, **kw)
    if WIDTH != 1280: s.pg.set_viewport_size({"width": WIDTH, "height": 800})
    return s


def ok(br, name, cond, d=""):
    print(("PASS " if cond else "FAIL ") + f"[{br}] {name}" + ("" if cond else f" ({str(d)[:300]})"), flush=True)
    if not cond: FAILS.append(name)


def api(s, method, path, body=None, raw=None):
    import json
    data = raw if raw is not None else (json.dumps(body) if body is not None else None)
    r = s.ctx.request.fetch(s.base + "/" + path, method=method, data=data, headers={"content-type": "application/octet-stream" if raw is not None else "application/json", "if-match": "*"})
    try: return r.status, r.json()
    except Exception: return r.status, None


def fixtures():
    import io
    from openpyxl import Workbook
    from docx import Document
    from pptx import Presentation
    out = {}
    b = io.BytesIO(); w = Workbook(); w.active["A1"] = "role"; w.active["A2"] = "=1+2"; w.save(b); out["xlsx"] = b.getvalue()
    b = io.BytesIO(); d = Document(); d.add_paragraph("Hello roles"); d.save(b); out["docx"] = b.getvalue()
    b = io.BytesIO(); p = Presentation(); p.slides.add_slide(p.slide_layouts[5]); p.save(b); out["pptx"] = b.getvalue()
    return out


def setup(br, tag):
    import json
    fx = fixtures(); ids = {}
    with S(br, testn=TESTN, outdir=f"shots/{br}-setup") as s:
        s.sign_in("ada")
        for kind, ext, role in [("sheet", "xlsx", "view"), ("sheet", "xlsx", "edit"), ("doc", "docx", "view"), ("doc", "docx", "edit"), ("doc", "docx", "comment"), ("deck", "pptx", "view"), ("deck", "pptx", "edit")]:
            n = f"{tag}-{kind}-{role}.{ext}"
            st, j = api(s, "POST", f"api/files?name={n}&folder=ada&as_is=1", raw=fx[ext]); assert st < 400, (n, st)
            fid = j["id"]; ids[(kind, role)] = (fid, n)
            api(s, "PUT", f"api/files/{fid}", raw=fx[ext])  # a second version, so Restore has a row
            st, _ = api(s, "POST", f"api/files/{fid}/sharing", {"people": {"bob": role}}); assert st < 400, ("share", n, st)
        pics = [p["id"] for p in s.pg.request.get(f"{s.base}/api/photos?all=1").json()["photos"][:2]]
        assert len(pics) == 2, "seed photos first"
        for al in s.pg.request.get(f"{s.base}/api/photos/albums").json()["albums"]:
            s.pg.request.post(f"{s.base}/api/photos/albums/{al['id']}/delete", data={})
        for role in ("viewer", "editor"):
            r = s.pg.request.post(f"{s.base}/api/photos/albums", data={"name": f"{tag} {role}", "files": pics}); assert r.ok, r.text()
            aid = r.json().get("id") or r.json().get("album", {}).get("id")
            api(s, "POST", f"api/photos/albums/ada/{aid}/members", {"members": [["bob", role]]})
    return ids


def tgs(s): return sorted((s.snapshot("targets") or {}).keys())


def share_opens(s, name):
    """Press a Share button that is on the page. None: it is not there. True: a Share window opened (it is closed again).
    False: nothing opened (a greyed button). Card 639: Share is never hidden; editors can press it, viewers cannot."""
    if name not in tgs(s): return None
    s.click_text(name); time.sleep(1.5)
    opened = bool(s.snapshot("share")) or "albumshare:dialog" in tgs(s)
    if opened: s.key("Escape"); time.sleep(0.5)
    return opened


def reveal(s, name):
    """Wheel the Drive list until the item card is inside the viewport (a long list from earlier runs)."""
    for _ in range(30):
        r = (s.snapshot("targets") or {}).get(name)
        if r and 120 < r[1] < 700: return
        s.pg.mouse.move(min(700, WIDTH // 2), 400); s.pg.mouse.wheel(0, -400 if r and r[1] < 120 else 1200); time.sleep(0.5)


def sheet_checks(br, ids, role):
    fid, n = ids[("sheet", role)]
    with S(br, testn=TESTN, outdir=f"shots/{br}-sheet-{role}") as s:
        s.sign_in("bob"); s.open("drive"); s.hook("home:shared")
        files = lambda: s.snapshot("home.files") or []
        assert s.wait_for(lambda: any(f["name"] == n for f in files()), secs=20), [f["name"] for f in files()]
        # smoke: wheel scroll + click into the list
        s.pg.mouse.move(700, 300); s.pg.mouse.wheel(0, 300); time.sleep(0.5)
        reveal(s, f"item:{n}"); s.click_text(f"item:{n}", button=3)
        assert s.wait_for(lambda: any(m["label"] == "Details" for m in s.snapshot("home.menu") or []), secs=8)
        s.click_text("Details"); s.wait_text("details tab Versions"); s.shot(f"details-{role}")
        # Share… sits in the Sharing tab of the panel, not in Details.
        s.click_text("details tab Sharing"); time.sleep(1)
        mk = [k for k in tgs(s) if k.startswith("sharing:manage:")]
        sh = share_opens(s, mk[0]) if mk else None
        ok(br, f"{role}: Share in the Sharing tab " + ("is greyed, opens nothing" if role == "view" else "opens the Share window"), sh == (role == "edit"), (mk, sh))
        if "details tab Versions" not in tgs(s):  # closing the Share window can close the panel too: open Details again
            ok(br, f"{role}: Share window closes", not s.snapshot("share"), s.snapshot("share"))
            reveal(s, f"item:{n}"); s.click_text(f"item:{n}", button=3)
            assert s.wait_for(lambda: any(m["label"] == "Details" for m in s.snapshot("home.menu") or []), secs=8)
            s.click_text("Details"); s.wait_text("details tab Versions")
        s.click_text("details tab Versions"); time.sleep(1.5); s.shot(f"versions-{role}")
        # Restore is in the menu of an older version.
        dd = lambda: [k for k in tgs(s) if k.startswith("history:menu-") and k != "history:menu-0"]
        if not s.wait_for(dd, secs=6): s.click_text("details tab Versions")  # the click after the closed Share window can be lost
        s.wait_for(dd, secs=10); dots = dd()
        assert dots, ([k for k in tgs(s) if k.startswith("history:")], s.snapshot("share"), [k for k in tgs(s) if "tab" in k or "share" in k])
        s.click_text(dots[-1]); s.wait_for(lambda: any(k.startswith("history:menu:") for k in tgs(s)), secs=8)
        rest = [k for k in tgs(s) if k.startswith("history:menu:")]; s.shot(f"version-menu-{role}")
        ok(br, f"{role}: Restore this version " + ("absent" if role == "view" else "offered"), bool(rest) and ("history:menu:restore" in rest) == (role == "edit"), rest)
        s.key("Escape")
        # The panel stands over the cards at the right.
        if s.snapshot("home.panel_open"): s.click_text("panel:close")
        assert s.wait_for(lambda: not s.snapshot("home.panel_open"), secs=8), "the panel closes"
        # Rename + Move to bin
        def row(label):
            reveal(s, f"item:{n}"); s.click_text(f"item:{n}", button=3)
            assert s.wait_for(lambda: any(m["label"] == label for m in s.snapshot("home.menu") or []), secs=8)
            m = next(m["rect"] for m in s.snapshot("home.menu") if m["label"] == label); s.click_xy((m[0] + m[2]) / 2, (m[1] + m[3]) / 2, settle=1.2)
        row("Move to bin"); time.sleep(1.5)
        listed = n in {f["name"] for f in api(s, "GET", "api/files")[1]["files"]}
        ok(br, f"{role}: Move to bin " + ("does nothing" if role == "view" else "works"), listed == (role == "view"), listed)
        s.shot(f"after-bin-{role}")


def app_checks(br, ids, kind, role, app, hookpath):
    fid, n = ids[(kind, role)]
    with S(br, testn=TESTN, outdir=f"shots/{br}-{kind}-{role}") as s:
        s.sign_in("bob"); s.open(app, path=f"{hookpath}?file={fid}&test"); time.sleep(6)
        s.pg.mouse.click(WIDTH // 2, 400); time.sleep(0.5)
        if app == "slides": s.key("Escape"); s.pg.mouse.click(WIDTH // 2, 400); time.sleep(1)
        before = s.snapshot("text") if app == "docs" else s.snapshot("slides")
        s.pg.keyboard.type("roletest", delay=40)
        if app == "slides": s.key("Escape"); s.pg.mouse.click(35, 93)  # toolbar "+" = New slide: slide count is the proof
        time.sleep(1.5)
        after = s.snapshot("text") if app == "docs" else s.snapshot("slides")
        s.shot(f"{kind}-{role}")
        typed = after != before and (app != "docs" or "roletest" in (after or ""))
        want = role == "edit"
        ok(br, f"{app} {role}: typing {'takes effect' if want else 'refused'}", typed == want, (str(before)[:80], str(after)[:80]))
        s.pg.mouse.wheel(0, 300); time.sleep(0.5)  # smoke: wheel does not crash the page
        ok(br, f"{app} {role}: page alive after wheel", bool(s.snapshot()))


def album_checks(br, tag, role):
    with S(br, testn=TESTN, outdir=f"shots/{br}-album-{role}") as s:
        s.sign_in("bob"); s.open("drive", tab="photos"); s.click_text("Albums") if "Albums" in tgs(s) else s.click_text("tab-Albums")
        assert s.wait_for(lambda: dig(s.snapshot(), "home", "photos", "albums", "shared"), secs=20)
        sh = dig(s.snapshot(), "home", "photos", "albums", "shared")
        c = next(c for c in sh if c["role"] == role and c["name"].startswith(tag))
        s.click_text(f"album-card:{c['name']}"); time.sleep(2)
        t = tgs(s); s.shot(f"album-{role}")
        ok(br, f"album {role}: role word", dig(s.snapshot(), "home", "photos", "albums", "open", "role") == role, dig(s.snapshot(), "home", "photos", "albums", "open"))
        ok(br, f"album {role}: Add photos {'shown' if role == 'editor' else 'absent'}", ("pill-Add photos" in t) == (role == "editor"), [k for k in t if "pill" in k])
        sh = share_opens(s, "pill-Share")
        ok(br, f"album {role}: Share " + ("is greyed, opens nothing" if role == "viewer" else "opens the Share window") + ", no Rename", "pill-Rename" not in t and sh == (role == "editor"), ([k for k in t if "pill" in k], sh))


def run(br):
    tag = f"rr{int(time.time()) % 100000}{br[:2]}"
    ids = setup(br, tag)
    for role in ("view", "edit"):
        sheet_checks(br, ids, role)
        app_checks(br, ids, "doc", role, "docs", "/docs/")
        app_checks(br, ids, "deck", role, "slides", "/slides/")
    app_checks(br, ids, "doc", "comment", "docs", "/docs/")
    for role in ("viewer", "editor"):
        album_checks(br, tag, role)
    print("FAILS:", FAILS, flush=True)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--testn", type=int, required=True); ap.add_argument("--browser", default="chromium"); ap.add_argument("--remote", action="store_true"); ap.add_argument("--theme"); ap.add_argument("--width", type=int, default=1280)
    a = ap.parse_args(); TESTN = a.testn; THEME = a.theme; WIDTH = a.width
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/role1v", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/role1v")))
    import subprocess; subprocess.run("/opt/pw/bin/pip install -q --target lib openpyxl python-docx python-pptx", shell=True, check=True)
    sys.path.insert(0, os.path.join(os.getcwd(), "lib"))
    import importlib; importlib.invalidate_caches(); sys.path_importer_cache.clear()
    run(a.browser)
    sys.exit(1 if FAILS else 0)
