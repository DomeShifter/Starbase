#!/usr/bin/env python3
# Last updated: 2026-12-01
"""E20 picture check, card 121: section titles (now the shared bold face) in every app, light + dark.
Run: card121_e20_titles.py http://<host>:<port> --browser chromium|firefox (ships itself to CT105).
Drive: Settings > Appearance title. Sheets/Docs/Slides: the Share window (its "Add people"/"People with access" titles).
Writes shots/<br>-e20-<app>-<scheme>.png crops; stack them with --stack <dir> afterwards (local, Pillow)."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))

OPEN = {"sheets": "/?new=1&test", "docs": "/docs/?new=1&test", "slides": None}


def stack(d):
    from PIL import Image, ImageDraw
    for br in ("chromium", "firefox"):
        rows = []
        for sch in ("light", "dark"):
            for app in ("drive", "sheets", "docs", "slides"):
                p = os.path.join(d, f"{br}-e20-{app}-{sch}.png")
                if not os.path.exists(p): print("FAIL missing crop", p); sys.exit(1)
                rows.append((f"{app} {sch}", Image.open(p).convert("RGB")))
        w = max(i.width for _, i in rows) + 110; h = sum(i.height + 6 for _, i in rows)
        out = Image.new("RGB", (w, h), (128, 128, 128)); dr = ImageDraw.Draw(out); y = 0
        for name, im in rows:
            dr.text((4, y + 4), name, fill=(0, 0, 0)); out.paste(im, (110, y)); y += im.height + 6
        out.save(os.path.join(d, f"{br}-e20-stack.png")); print("stack", br, out.size)


def main():
    a = sys.argv[1:]
    if "--stack" in a: return stack(a[a.index("--stack") + 1])
    from starbase_ui import Session, ship_and_run
    remote = "--remote" in a; a = [x for x in a if x != "--remote"]; base = a[0]
    br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    if not remote:
        out = os.path.expanduser("~/.cache/starbase-shots/c121")
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/card121e20", pyname="card121_e20_titles.py", shots_to=out))
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    for sch in ("light", "dark"):
        with Session(br, base=base, theme=sch) as s:
            s.pg.emulate_media(color_scheme=sch); s.sign_in("ada")
            rec(f"account scheme {sch} saved", s.pg.request.post(f"{s.base}/api/me/appearance", data={"scheme": sch}).status == 200)
            tg = lambda: s.snapshot("targets") or {}
            s.open("drive", path="/?test"); time.sleep(2)
            s.wait_for(lambda: "account:avatar" in tg(), secs=40); s.click_text("account:avatar", button=3)
            r = s.wait_for(lambda: tg().get("appearance:now"), secs=10)
            if not r: rec(f"drive {sch}: Appearance shown", False, sorted(tg())[:12])
            else:
                x, y = r[0], r[1]  # title sits just above the choice row
                s.pg.screenshot(path=f"shots/{br}-e20-drive-{sch}.png", clip={"x": max(0, x - 260), "y": max(0, y - 190), "width": 520, "height": 210})
                rec(f"drive {sch}: crop", True, r)
            for app in ("sheets", "docs", "slides"):
                s.open(app, path=OPEN[app]) if OPEN[app] else s.open(app); time.sleep(4)
                ok = s.wait_for(lambda: "bar:share" in tg(), secs=40)
                if not ok: rec(f"{app} {sch}: share button", False, sorted(tg())[:12]); continue
                s.click_text("bar:share"); time.sleep(2)
                d = s.wait_for(lambda: tg().get("share:dialog"), secs=10)
                if not d:  # Docs/Slides Share windows report no share:dialog rect: crop the centred window from the viewport
                    vw, vh = s.pg.viewport_size["width"], s.pg.viewport_size["height"]
                    s.pg.screenshot(path=f"shots/{br}-e20-{app}-{sch}.png", clip={"x": vw / 2 - 280, "y": vh / 2 - 260, "width": 560, "height": 300})
                    rec(f"{app} {sch}: crop (centre, no share:dialog rect)", True, ""); s.pg.keyboard.press("Escape"); time.sleep(1); continue
                # d = [cx, cy, w, h] centre-based or [x, y, w, h]; crop the top 170 px of the window
                cx, cy, w, h = (list(d) + [520, 400])[:4]
                left = cx - w / 2 if cx > w / 2 else cx; top = cy - h / 2 if cy > h / 2 else cy
                s.pg.screenshot(path=f"shots/{br}-e20-{app}-{sch}.png", clip={"x": max(0, left), "y": max(0, top), "width": min(w, 560), "height": 200})
                rec(f"{app} {sch}: crop", True, d); s.pg.keyboard.press("Escape"); time.sleep(1)
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


main()
