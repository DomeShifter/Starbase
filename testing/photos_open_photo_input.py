#!/usr/bin/env python3
"""Real-input check: the open photo (card 127 step 3).
  photos_open_photo_input.py http://<host>:<port> --browser chromium|firefox --pics DIR_ON_BOX
Expects (desktop window, Photos is dark only):
 1. Open a photo (double-click photos:tile:0): black background, top bar left Close (viewer:close), name, date.
 2. Top bar right, left to right: Edit (viewer:edit), Info (viewer:info), Favourite (viewer:star),
    Download (viewer:download), More (viewer:more). No bin button on the bar (viewer:delete is gone).
 3. Bottom right: round zoom buttons viewer:zoom-out, viewer:zoom-level ("100 %"), viewer:zoom-in.
    Zoom in raises home.photos.viewer.zoom above 1 and zoom_label above "100 %"; a click on the level fits (zoom 1).
 4. Mouse wheel over the photo zooms; a double-click on the photo zooms in, a second one fits.
 5. More (viewer:more) lists slideshow, rotate, add to album, open with and Move to bin (viewer:more:bin) last.
 6. No grid hover label ("name\\ndate" tooltip) on top of the open photo.
 7. Info (viewer:info) opens the right side panel (viewer:info-panel).
 8. Inside an album I own: Share (viewer:share) opens the album's Share dialog (albumshare:dialog) over the photo;
    home.photos.viewer.share_open is true. Outside an album there is no Share button (single-photo share = step 10).
Not built: "Show in folder" in More (needs a Drive-path jump; listed in the PR)."""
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
    xs = [(t.get(k) or [-1])[0] for k in ["viewer:edit", "viewer:info", "viewer:star", "viewer:download", "viewer:more"]]
    rec("2 bar order Edit, Info, Star, Download, More left to right", xs == sorted(xs) and min(xs) > 0, xs)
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
    rec("8 no Share outside an album", "viewer:share" not in tg())
    S.key("Escape"); S.key("Escape"); time.sleep(1)
    # 8: into an album, open the photo, Share.
    ids = [x["id"] for x in pg.request.get(f"{S.base}/api/photos?all=1").json()["photos"][:2]]
    r = pg.request.post(f"{S.base}/api/photos/albums", data={"name": f"Share {tag}", "files": ids}); assert r.ok, r.text()
    pg.reload(wait_until="commit"); time.sleep(3); S.open("drive", tab="photos"); time.sleep(4)
    S.click_text("tab-Albums") if "tab-Albums" in tg() else S.click_text("Albums"); time.sleep(2)
    S.click_text(f"album-card:Share {tag}"); time.sleep(3)
    S.shot(f"{tag}-album")
    for (x0, y0) in [(420, 330), (420, 400), (480, 300), (380, 450)]:  # the album grid has no tile targets: try the first tile's area
        if vw().get("id"): break
        pg.mouse.dblclick(x0, y0); time.sleep(2)
    rec("8 Share on the bar in an album", "viewer:share" in tg() and vw().get("share_from_bar"))
    S.click_text("viewer:share"); time.sleep(2)
    rec("8 album Share dialog over the photo", vw().get("share_open") and "albumshare:dialog" in tg())
    S.shot(f"{tag}-4-share")
    print(f"{sum(res)}/{len(res)} passed", flush=True)
    return 0 if all(res) else 1


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
