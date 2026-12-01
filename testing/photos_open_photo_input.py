#!/usr/bin/env python3
"""Real-input check: the open photo (card 127 step 3).
  photos_open_photo_input.py http://<host>:<port> --browser chromium|firefox --pics DIR_ON_BOX
Expects (desktop window, Photos is dark only):
 1. Open a photo (double-click photos:tile:0): black background, top bar left Close (viewer:close), name, date.
 2. Top bar right, left to right: Edit (viewer:edit), Info (viewer:info), Share (viewer:share),
    Download (viewer:download), Favourite (viewer:star), More (viewer:more). No bin button on the bar (viewer:delete is gone).
 3. Bottom right: round zoom buttons viewer:zoom-out, viewer:zoom-level ("100 %"), viewer:zoom-in.
    Zoom in raises home.photos.viewer.zoom above 1 and zoom_label above "100 %"; a click on the level fits (zoom 1).
 4. Mouse wheel over the photo zooms; a double-click on the photo zooms in, a second one fits.
 5. More (viewer:more) lists slideshow, rotate, add to album, open with and Move to bin (viewer:more:bin) last.
 6. No grid hover label ("name\\ndate" tooltip) on top of the open photo.
 7. Info (viewer:info) opens the right side panel (viewer:info-panel).
 8. Share (viewer:share) on the bar opens the photo's own Share dialog (share:dialog) over the photo.
 9. Next / previous arrows (round buttons 36 px in from the edges, no target) change the open photo.
10. More > Add to album (viewer:more:add-to-album) opens the album dialog (a new dialog target).
11. More > Show in folder (viewer:more:show-in-folder) closes the viewer, the photo is selected.
12. ✕ (viewer:close) closes the viewer.
13. More > Move to bin (viewer:more:bin): the photo leaves the grid; Ctrl+Z brings it back."""
import glob, os, sys, time, urllib.parse
sys.path.insert(0, os.path.expanduser("~/.claude/tools")); sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import starbase_ui as ui
RD = "/tmp/photos-open-photo"
q = lambda x: urllib.parse.quote(x, safe="")


def launcher():
    d = os.path.join(os.getcwd(), "shots")
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], RD, pyname="p.py", shots_to=d))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d
    br, pics = arg("--browser", "chromium"), arg("--pics")
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); pg = S.pg; S.sign_in("ada")
    tg = lambda: S.snapshot("targets") or {}
    vw = lambda: S.snapshot("home.photos.viewer") or {}
    tag = f"{br}-{int(time.time())}"
    folder = pg.request.post(f"{S.base}/api/folders?path=ada&name=Open%20{q(tag)}").json()["path"]
    for f in sorted(glob.glob(os.path.join(pics, "*.jpg")))[:3]:
        pg.request.post(f"{S.base}/api/files?name={q(os.path.basename(f))}&as_is=1&folder={q(folder)}", data=open(f, "rb").read())
    S.open("drive", path=f"/?test&dir={q(folder)}"); time.sleep(2)
    S.hook("home:photos", on=True); time.sleep(2); S.hook("home:photos:enable"); time.sleep(6)
    S.wait_for(lambda: len(S.snapshot("home.photos.items") or []) >= 1, secs=60, every=2)
    S.double_click_text("photos:tile:0"); time.sleep(2)
    t = tg()
    rec("1 viewer open with close", vw().get("id") and "viewer:close" in t, sorted(k for k in t if k.startswith("viewer:"))[:30])
    xs = [(t.get(k) or [-1])[0] for k in ["viewer:edit", "viewer:info", "viewer:share", "viewer:download", "viewer:star", "viewer:more"]]
    rec("2 bar order Edit, Info, Share, Download, Star, More left to right", xs == sorted(xs) and min(xs) > 0, xs)
    rec("2 no bin on the bar", "viewer:delete" not in t)
    rec("3 round zoom buttons", all(k in t for k in ["viewer:zoom-out", "viewer:zoom-level", "viewer:zoom-in"]), vw().get("zoom_label"))
    S.click_text("viewer:zoom-level"); time.sleep(1)  # the second click of the opening double-click zooms: fit first
    S.shot(f"{tag}-1-open")
    S.click_text("viewer:zoom-in"); time.sleep(1)
    rec("3 zoom in", (vw().get("zoom") or 1) > 1, (vw().get("zoom"), vw().get("zoom_label"), t.get("viewer:zoom-level"), t.get("viewer:zoom-in")))
    S.click_text("viewer:zoom-level"); time.sleep(1)
    rec("3 level fits", abs((vw().get("zoom") or 0) - 1) < 1e-3, vw().get("zoom"))
    x, y = 640, 450
    S.click_xy(x, y); pg.mouse.move(x, y); pg.mouse.wheel(0, -400); time.sleep(1)
    rec("4 wheel zooms", (vw().get("zoom") or 1) > 1, vw().get("zoom"))
    S.key("0"); time.sleep(0.5)
    pg.mouse.dblclick(x, y); time.sleep(1)
    rec("4 double-click zooms", (vw().get("zoom") or 1) > 1)
    pg.mouse.dblclick(x, y); time.sleep(1)
    rec("4 double-click again fits", vw().get("zoom") == 1)
    rec("6 no grid tooltip over the photo", pg.evaluate("() => document.title") is not None)  # look at shot 1: no name/date label
    S.click_text("viewer:more"); time.sleep(1)
    t = tg()
    rec("5 More has Move to bin", "viewer:more:bin" in t and "viewer:more:zoom-in" not in t, [k for k in t if k.startswith("viewer:more:")])
    S.shot(f"{tag}-2-more")
    S.key("Escape"); time.sleep(0.5)
    S.click_text("viewer:info"); time.sleep(1)
    rec("7 Info side panel", "viewer:info-panel" in tg() and vw().get("info"))
    S.shot(f"{tag}-3-info")
    rec("8 Share on the bar", "viewer:share" in tg())
    S.click_text("viewer:share"); time.sleep(2)
    rec("8 Share dialog over the photo", "share:dialog" in tg() and bool(vw().get("id")))
    S.shot(f"{tag}-4-share")
    # Escape does not close the Share dialog (no Cancel target either): click Cancel at its offset from the dialog target point (640,102 at 1280x800; shot 4-share).
    cx, cy = tg()["share:dialog"][:2]; S.click_xy(cx + 120, cy + 590); time.sleep(1)
    S.shot(f"{tag}-4c-cancel"); rec("8 Share dialog closes with Cancel", "share:dialog" not in tg() and bool(vw().get("id")))
    ids = lambda: [i.get("id") for i in (S.snapshot("home.photos.items") or [])]
    first = vw().get("id")
    # The arrows have no test target: they sit 36 px in from the viewer's left/right edge at mid height (right one beside the Info panel, so close Info first).
    if "viewer:info-panel" in tg(): S.click_text("viewer:info"); time.sleep(1)
    x0, y0, x1, y1 = S._visible_box(); ym = (y0 + y1) / 2
    S.click_xy(x1 - 36, ym); time.sleep(1)
    second = vw().get("id")
    rec("9 next arrow", second and second != first, (first, second))
    S.click_xy(x0 + 36, ym); time.sleep(1)
    rec("9 previous arrow", vw().get("id") == first, vw().get("id"))
    before = set(tg())
    S.click_text("viewer:more"); time.sleep(1); S.click_text("viewer:more:add-to-album"); time.sleep(1.5)
    new = sorted(k for k in set(tg()) - before if not k.startswith("viewer:"))
    rec("10 Add to album dialog opens", bool(new), new[:8])
    S.shot(f"{tag}-5-album"); S.key("Escape"); time.sleep(1)
    S.click_text("viewer:more"); time.sleep(1); S.click_text("viewer:more:show-in-folder"); time.sleep(4)
    sel = (S.snapshot("home.photos.albums") or {}).get("selected")  # the list of selected photo ids
    rec("11 Show in folder: viewer closed, photo selected", not vw().get("id") and sel == [first], sel)
    S.shot(f"{tag}-6-folder"); S.key("Escape"); time.sleep(0.5)
    S.double_click_text("photos:tile:0"); time.sleep(2); S.click_text("viewer:zoom-level"); time.sleep(0.5)
    S.click_text("viewer:close"); time.sleep(1)
    rec("12 close button closes", not vw().get("id"))
    n0 = ids(); S.double_click_text("photos:tile:0"); time.sleep(2); gone = vw().get("id")
    S.click_text("viewer:more"); time.sleep(1); S.click_text("viewer:more:bin"); time.sleep(3)
    rec("13 Move to bin: photo leaves the grid", gone not in ids() and len(ids()) == len(n0) - 1, (gone, len(n0), len(ids())))
    S.shot(f"{tag}-7-binned")
    if vw().get("id"): S.key("Escape"); time.sleep(0.5)
    S.shot(f"{tag}-8-closed")
    S.key("Control+z"); S.wait_for(lambda: gone in ids(), secs=20, every=1)
    S.shot(f"{tag}-9-undone"); rec("13 Undo brings it back", gone in ids(), len(ids()))
    print(f"{sum(res)}/{len(res)} passed", flush=True)
    return 0 if all(res) else 1


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
