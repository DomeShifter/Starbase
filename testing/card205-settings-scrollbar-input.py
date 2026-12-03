#!/usr/bin/env python3
"""Real-input check of card 205 (Settings: one clear scroll bar), Chromium + Firefox.
Places: Drive light, Drive dark (Settings > Appearance > Light/Dark), Photos (always dark).
 1. Window 1280x520 (so the tabs overflow). Right-click the avatar -> Settings.
 2. Every tab (Appearance, Folders, Photos, Backups): target settings:scroll exists (the tab's ONE scroll area).
 3. account.settingsDialog.scrollHandle is [128,134,139] light / [107,112,121] dark.
 4. Pixels of the bar (the 14 px right of settings:scroll, which is the viewport without the bar; Photos + Backups tabs): only two colours, the card and the
    handle (no second track strip / gap = one continuous track); the handle colour is really drawn.
 5. Photos + Backups tab: wheel over settings:scroll moves the content (the tab's top target changes y), the
    tabs (tab:Appearance) stay put; drag the handle (x = right edge + 7) down: content moves again.
 6. Crops of each bar saved at 2x + one shot per tab: LOOK at them.
    Rects: targets gives centres, target_sizes the [w, h].
 7. Smoke (Drive): close Settings, type in search (reaches home.search), click a file (selects), wheel-scroll the
    list (it moves). Photos: wheel the grid, type in its search.
    card205-settings-scrollbar-input.py --testn 47
"""
import base64, os, sys, time
from urllib.parse import quote

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]
WANT = {"light": [128, 134, 139], "dark": [107, 112, 121]}
TOP = {"Photos": "settings:photos-enabled", "Backups": "settings:backups-enabled"}
# Count bar pixels by colour in the page (no Pillow on the browser box): card colour, handle colour, other.
PIX = """async ([b64, hx, card]) => {
  const bin = Uint8Array.from(atob(b64), c => c.charCodeAt(0));
  const bmp = await createImageBitmap(new Blob([bin], {type: 'image/png'}));
  const c = new OffscreenCanvas(bmp.width, bmp.height), g = c.getContext('2d'); g.drawImage(bmp, 0, 0);
  const d = g.getImageData(0, 0, bmp.width, bmp.height).data;
  const near = (i, k) => Math.abs(d[i]-k[0]) + Math.abs(d[i+1]-k[1]) + Math.abs(d[i+2]-k[2]) <= 24;
  let n = {card: 0, handle: 0, other: 0, total: 0}; const others = {};
  for (let i = 0; i < d.length; i += 4) { n.total++;
    if (near(i, card)) n.card++; else if (near(i, hx)) n.handle++;
    else { n.other++; const k = d[i]+','+d[i+1]+','+d[i+2]; others[k] = (others[k]||0)+1; } }
  n.top = Object.entries(others).sort((a,b)=>b[1]-a[1]).slice(0,4); return n; }"""
CARD = """async ([b64]) => { const bin = Uint8Array.from(atob(b64), c => c.charCodeAt(0));
  const bmp = await createImageBitmap(new Blob([bin], {type: 'image/png'}));
  const c = new OffscreenCanvas(1, 1), g = c.getContext('2d'); g.drawImage(bmp, 0, 0, 1, 1, 0, 0, 1, 1);
  return Array.from(g.getImageData(0, 0, 1, 1).data.slice(0, 3)); }"""


def place_run(s, br, place, theme, rec):
    tg = lambda: s.snapshot("targets") or {}  # noqa: E731
    dlg = lambda: s.snapshot("account.settingsDialog") or {}  # noqa: E731
    s.click_text("account:avatar", button=3)
    rec("settings opens", s.wait_for(lambda: dlg().get("width") and "tab:Appearance" in tg(), secs=10), dlg())
    s.click_text("tab:Appearance"); time.sleep(1)
    if place == "drive":
        s.click_text(f"appearance:scheme:{theme}"); time.sleep(1.5)
    rec("handle colour", dlg().get("scrollHandle") == WANT[theme], dlg().get("scrollHandle"))
    tabs = [t for t in ("Appearance", "Folders", "Photos", "Backups") if f"tab:{t}" in tg()]
    rec("owner sees 4 tabs", len(tabs) == 4, tabs)
    for tab in tabs:
        s.click_text(f"tab:{tab}"); time.sleep(1.5)
        t = tg()
        rec(f"{tab}: one scroll area", "settings:scroll" in t, sorted(k for k in t if k.startswith("settings:"))[:6])
        s.shot(f"card205-{br}-{place}-{theme}-{tab}")
        if tab not in TOP: continue
        mark = TOP[tab]
        if mark not in t or "settings:scroll" not in t:
            rec(f"{tab}: marker {mark} drawn", False, sorted(t)[:10]); continue
        (cx, cy), (w, h) = t["settings:scroll"], (s.snapshot("target_sizes") or {}).get("settings:scroll") or (0, 0)
        if not w or not h:
            rec(f"{tab}: settings:scroll size", False, (w, h)); continue
        x, y = cx - w / 2, cy - h / 2
        y0, ty0 = t[mark][1], t["tab:Appearance"][1]
        png = s.pg.screenshot(clip={"x": x + w, "y": y, "width": 14, "height": h}, scale="device")
        s.pg.screenshot(path=f"shots/card205-{br}-{place}-{theme}-{tab}-bar.png", clip={"x": x + w - 30, "y": y - 20, "width": 50, "height": h + 40}, scale="device")
        cardpx = s.pg.evaluate(CARD, [base64.b64encode(s.pg.screenshot(clip={"x": x + w - 30, "y": y + 4, "width": 1, "height": 1})).decode()])
        n = s.pg.evaluate(PIX, [base64.b64encode(png).decode(), WANT[theme], cardpx])
        rec(f"{tab}: bar = card + handle only (one track)", n["other"] <= 0.06 * n["total"], {"card": cardpx, **n})
        rec(f"{tab}: handle drawn", n["handle"] >= 0.08 * n["total"], n)
        s.pg.mouse.move(x + w / 2, y + h / 2); s.pg.mouse.wheel(0, 300); time.sleep(1)
        t1 = tg(); y1 = t1[mark][1] if mark in t1 else -9999
        rec(f"{tab}: wheel scrolls", y1 != y0, (y0, y1))
        ty1 = (t1.get("tab:Appearance") or [0, -1])[1]
        rec(f"{tab}: tabs stay put", ty1 == ty0, (ty0, ty1))
        s.shot(f"card205-{br}-{place}-{theme}-{tab}-wheeled")
        s.pg.mouse.wheel(0, -2000); time.sleep(1)
        rec(f"{tab}: wheel back to top", (tg().get(mark) or [0, -1])[1] == y0, (tg().get(mark) or [0, -1])[1])
        s.pg.mouse.move(x + w + 7, y + 30); s.pg.mouse.down(); s.pg.mouse.move(x + w + 7, y + h * 0.7, steps=10); s.pg.mouse.up(); time.sleep(1)
        t2 = tg(); y2 = t2[mark][1] if mark in t2 else -9999
        rec(f"{tab}: handle drag scrolls", y2 != y0, (y0, y2))
        s.pg.screenshot(path=f"shots/card205-{br}-{place}-{theme}-{tab}-bar-dragged.png", clip={"x": x + w - 30, "y": y - 20, "width": 50, "height": h + 40}, scale="device")
        s.pg.mouse.move(x + w / 2, y + h / 2); s.pg.mouse.wheel(0, -2000); time.sleep(0.6)
    s.key("Escape"); time.sleep(1)
    rec("settings closes", "tab:Photos" not in tg(), "")


def smoke(s, br, place, rec):
    tg = lambda: s.snapshot("targets") or {}  # noqa: E731
    if place == "drive":
        word = f"c205{br[:2]}"
        s.click_text("drive:search"); s.pg.keyboard.type(word, delay=30)
        rec("smoke: typing reaches Drive search", s.wait_for(lambda: word in str((s.snapshot("home") or {}).get("search")), secs=10), (s.snapshot("home") or {}).get("search"))
        it = f"item:{word}-03.txt"
        if not s.wait_for(lambda: tg().get(it), secs=10):
            rec("smoke: item listed", False, it); return
        r = tg()[it]; s.click_xy(r[0] + 40, r[1] + 10)
        rec("smoke: click selects an item", s.wait_for(lambda: (s.snapshot("home") or {}).get("selected") == 1, secs=10), (s.snapshot("home") or {}).get("selected"))
        y0 = tg()[it][1]; s.pg.mouse.move(r[0] + 40, y0 + 10); s.pg.mouse.wheel(0, 1500); time.sleep(1.5)
        y1 = (tg().get(it) or [0, None])[1]
        rec("smoke: wheel scrolls the list", y1 != y0, (y0, y1))
    else:
        clip = {"x": 300, "y": 120, "width": 900, "height": 360}
        a0 = s.pg.screenshot(clip=clip); s.pg.mouse.move(700, 350); s.pg.mouse.wheel(0, 1200); time.sleep(1.5)
        rec("smoke photos: wheel scrolls the grid", s.pg.screenshot(clip=clip) != a0, "")
        s.click_text("photo-search"); s.pg.keyboard.type("zz205", delay=30); time.sleep(1.5)
        rec("smoke photos: typing reaches search", "zz205" in str(s.snapshot()), "")
    s.shot(f"card205-{br}-{place}-smoke")


def run(base, testn):
    fails = 0
    for br in BROWSERS:
        for place, theme in (("drive", "light"), ("drive", "dark"), ("photos", "dark")):
            res = {}

            def rec(name, ok, info):
                res[name] = bool(ok)
                if not ok: print(f"  fail [{br} {place} {theme}] {name}: {str(info)[:300]}", flush=True)
            try:
                with Session(br, testn=testn, base=base, outdir="shots", theme=theme) as s:
                    s.pg.set_viewport_size({"width": 1280, "height": 520})
                    s.sign_in("ada")
                    if place == "drive":
                        req = s.pg.request; word = f"c205{br[:2]}"
                        listing = req.get(f"{s.base}/api/files")
                        if not listing.ok: rec("file list API", False, listing.status)
                        elif f"{word}-03.txt" not in listing.text():
                            for i in range(40): req.post(f"{s.base}/api/files?folder=ada&name={quote(word)}-{i:02d}.txt&as_is=1", data=b"x")
                        s.open("drive"); s.hook("home:photos", on=False); time.sleep(2)
                    else:
                        s.open("drive", tab="photos"); time.sleep(3)
                    place_run(s, br, place, theme, rec)
                    smoke(s, br, place, rec)
            except Exception as e:
                rec("no exception", False, f"{type(e).__name__}: {str(e)[:200]}")
            ok = bool(res) and all(res.values())
            print(f"{'PASS' if ok else 'FAIL'} [{br} {place} {theme}] {sum(res.values())}/{len(res)} checks", flush=True)
            fails += not ok
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d  # noqa: E731
    testn = int(arg("--testn", 0)) or None
    base = arg("--base")
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/b205"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/card205", pyname="card205_settings_scrollbar_input.py", shots_to=out))
    sys.exit(1 if run(base, testn) else 0)
