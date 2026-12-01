#!/usr/bin/env python3
# Last updated: 2026-12-01
"""Real-input check, card 121 (Colour scheme: Match system | Light | Dark). Run: card121_appearance.py http://<host>:<port> --browser chromium|firefox (ships itself to CT105)
Snapshot: account.scheme = {choice, system_dark, dark}. Targets: appearance:scheme:system|light|dark, appearance:now."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run


def main():
    a = sys.argv[1:]; remote = "--remote" in a
    a = [x for x in a if x != "--remote"]; base = a[0]
    br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    if not remote:
        out = os.path.expanduser("~/.cache/starbase-shots/c121")
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/card121", pyname="card121_appearance.py", shots_to=out))
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    with Session(br, base=base, theme="light") as s:
        tg = lambda: s.snapshot("targets") or {}
        sc = lambda: (s.snapshot("home.account.scheme") or s.snapshot("account.scheme") or {})
        def ck(name, **kw):  # busy box: wait for the target (missing after 40 s = the click below fails loudly)
            s.wait_for(lambda: name in tg(), secs=40); s.click_text(name, **kw)
        s.pg.emulate_media(color_scheme="light")
        for cs, want_dark in (("dark", True), ("light", False)):
            pgx = s.ctx.new_page(); pgx.emulate_media(color_scheme=cs); pgx.goto(s.base + "/", wait_until="commit")
            pgx.wait_for_selector("#ss_username", state="visible", timeout=90000); time.sleep(1)
            lum = pgx.evaluate("(()=>{const m=getComputedStyle(document.getElementById('ss_signin_back') || document.body).backgroundColor.match(/\\d+/g).map(Number);return (m[0]+m[1]+m[2])/3})()")
            rec(f"sign-in page follows browser ({cs})", (lum < 128) == want_dark, lum); pgx.screenshot(path=f"shots/{br}-signin-{cs}.png"); pgx.close()
        s.sign_in("ada")
        # earlier runs (and the E20 script) leave a choice saved to ada's account: start from Match system.
        # The never-set default is covered by bob below (nothing saved: his browser decides).
        rec("reset ada to Match system", s.pg.request.post(f"{s.base}/api/me/appearance", data={"scheme": "system"}).status == 200)
        s.open("drive", path="/?test"); time.sleep(2)
        ck("account:avatar", button=3)
        rec("Settings opens on Appearance", s.wait_for(lambda: tg().get("appearance:now"), secs=8))
        t = tg(); xs = [t.get(f"appearance:scheme:{k}", [0])[0] for k in ("system", "light", "dark")]
        rec("three parts, left to right: Match system, Light, Dark", all(xs) and xs == sorted(xs), xs)
        rec("default is Match system", sc().get("choice") == "system", sc())
        s.shot(f"{br}-1-default-light")
        ck("appearance:scheme:dark"); time.sleep(1)
        rec("Dark: choice saved and dark showing", sc().get("choice") == "dark" and sc().get("dark") is True, sc()); s.shot(f"{br}-2-dark")
        s.pg.reload(wait_until="commit"); time.sleep(3)
        ck("account:avatar", button=3); s.wait_for(lambda: tg().get("appearance:now"), secs=8)
        rec("Dark survives a reload", sc().get("choice") == "dark", sc())
        ck("appearance:scheme:system"); time.sleep(1)
        s.pg.emulate_media(color_scheme="dark"); time.sleep(2)
        rec("Match system turns dark live, no reload", sc().get("dark") is True and sc().get("system_dark") is True, sc()); s.shot(f"{br}-3-system-dark")
        ck("appearance:scheme:light"); time.sleep(1)
        rec("Light wins over a dark computer", sc().get("dark") is False, sc()); s.shot(f"{br}-4-light-on-dark-computer")
        s.pg.emulate_media(color_scheme="light")
        # mockup gate: Settings > Appearance at 1280/960/640, light + dark
        for k in ("light", "dark"):
            ck(f"appearance:scheme:{k}"); time.sleep(1)
            for w in (1280, 960, 640):
                s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
                if not tg().get("appearance:now"):
                    ck("account:avatar", button=3); s.wait_for(lambda: tg().get("appearance:now"), secs=8)
                rec(f"Appearance visible at {w} {k}", bool(tg().get("appearance:now")), tg().get("appearance:now")); s.shot(f"{br}-mock-{w}-{k}")
        s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1)
        # Photos stays dark under Light
        ck("appearance:scheme:light"); time.sleep(1)
        s.pg.keyboard.press("Escape"); s.open("drive", tab="photos"); time.sleep(3)
        rec("Photos under Light: choice light", sc().get("choice") == "light", sc()); s.shot(f"{br}-6-photos-under-light")
        # the choice reaches Docs and Slides (one shared reader): Dark, Light, Match system
        def pick(k):
            s.open("drive", path="/?test"); time.sleep(2)
            ck("account:avatar", button=3); s.wait_for(lambda: tg().get("appearance:now"), secs=8)
            ck(f"appearance:scheme:{k}"); time.sleep(1)
        def app_dark(app):
            s.open(app); time.sleep(3)
            if app == "docs": v = s.snapshot("theme.interface"); return None if v is None else v == "dark"
            return s.snapshot("theme.dark")
        for k, want in (("dark", True), ("light", False)):
            pick(k)
            for app in ("docs", "slides"):
                got = app_dark(app); rec(f"{k} chosen in Drive: {app} is {k}", got is not None and got == want, got); s.shot(f"{br}-9-{app}-{k}")
        pick("system")
        for cs, want in (("dark", True), ("light", False)):
            s.pg.emulate_media(color_scheme=cs)
            for app in ("docs", "slides"):
                got = app_dark(app); rec(f"Match system, browser {cs}: {app}", got is not None and got == want, got)
        s.pg.emulate_media(color_scheme="light")
        # smoke (card 109): Drive, Docs, Slides: click into the content, type, wheel-scroll; each must take effect
        s.pg.evaluate("localStorage.removeItem('starbase_drive_dark'); localStorage.setItem('starbase.scheme','light')")
        from urllib.parse import quote
        req = s.pg.request; tag = f"c121s{br[:2]}{int(time.time()) % 100000}"
        fol = req.post(f"{s.base}/api/folders?path=ada&name={quote(tag)}").json()["path"]
        for i in range(40): req.post(f"{s.base}/api/files?folder={quote(fol)}&name={tag}-{i:02d}.txt&as_is=1", data=b"x")
        s.open("drive", path="/?test"); s.hook("home:photos", on=False); time.sleep(2)  # Drive remembers the Photos tab from above
        if not s.wait_for(lambda: "drive:search" in tg(), secs=30): s.shot(f"{br}-8-no-search"); rec("smoke drive: search box shown", False, sorted(tg())[:15])
        s.click_text("drive:search"); s.pg.keyboard.type(tag, delay=30)
        rec("smoke drive: typing reaches search", s.wait_for(lambda: tag in str((s.snapshot("home") or {}).get("search")), secs=10), (s.snapshot("home") or {}).get("search"))
        it = f"item:{tag}-03.txt"
        ok = s.wait_for(lambda: tg().get(it), secs=10)
        if not ok: rec("smoke drive: item listed", False, it)
        else:
            ck(it)
            rec("smoke drive: click selects an item", s.wait_for(lambda: (s.snapshot("home") or {}).get("selected") == 1, secs=10), (s.snapshot("home") or {}).get("selected"))
            y0 = tg()[it][1]; s.pg.mouse.move(tg()[it][0] + 40, y0 + 10); s.pg.mouse.wheel(0, 1500); time.sleep(1.5)
            y1 = (tg().get(it) or [0, None])[1]
            rec("smoke drive: wheel scrolls the list", y1 != y0, (y0, y1))
        s.shot(f"{br}-8-smoke-drive")
        for app in ("docs", "slides"):
            s.open(app); time.sleep(4)
            clip = {"x": 200, "y": 150, "width": 800, "height": 500}
            a0 = s.pg.screenshot(clip=clip); before = str(s.snapshot())
            s.pg.mouse.click(640, 420); time.sleep(1); a0 = s.pg.screenshot(clip=clip); s.pg.keyboard.type("smokeword", delay=20); time.sleep(1.5)
            a1 = s.pg.screenshot(clip=clip)
            rec(f"smoke {app}: click + typing changes the content", "smokeword" in str(s.snapshot()) or a1 != a0, "")
            s.pg.mouse.move(640, 420); s.pg.mouse.wheel(0, 900); time.sleep(1.5)
            rec(f"smoke {app}: wheel scrolls the content", s.pg.screenshot(clip=clip) != a1, ""); s.shot(f"{br}-8-smoke-{app}")
        # leave Dark saved to ada's account for the second browser profile below
        rec("account choice saved", req.post(f"{s.base}/api/me/appearance", data={"scheme": "dark"}).status == 200)
    # a second browser profile (fresh storage, computer light): the account's Dark wins, Docs + Slides first (Drive never opened here)
    with Session(br, base=base, theme="light") as s:
        s.pg.emulate_media(color_scheme="light")
        s.pg.add_init_script("localStorage.removeItem('starbase.scheme');localStorage.removeItem('starbase_drive_dark')")
        s.sign_in("ada")
        for app in ("docs", "slides"):
            s.open(app); time.sleep(4)
            got = (s.snapshot("theme.interface") == "dark") if app == "docs" else s.snapshot("theme.dark")
            rec(f"second profile: {app} opens dark from the account", got is True, got); s.shot(f"{br}-10-profile2-{app}")
        s.open("drive", path="/?test"); time.sleep(3)
        sc = lambda: (s.snapshot("home.account.scheme") or s.snapshot("account.scheme") or {})
        rec("second profile: Drive shows Dark from the account", sc().get("choice") == "dark", sc()); s.shot(f"{br}-10-profile2-drive")
    # old Dark switch carries over (own session: the harness theme= option rewrites that key on every load).
    # bob: nothing saved to his account, so this browser's old switch decides.
    with Session(br, base=base) as s:
        sc = lambda: (s.snapshot("home.account.scheme") or s.snapshot("account.scheme") or {})
        s.sign_in("bob"); s.open("drive", path="/?test")
        s.pg.add_init_script("if(!sessionStorage.seeded){sessionStorage.seeded=1;localStorage.removeItem('starbase.scheme');localStorage.setItem('starbase_drive_dark','1')}")
        s.open("drive", path="/?test"); time.sleep(2)
        rec("old Dark switch carries over", sc().get("choice") == "dark" and sc().get("dark") is True, sc()); s.shot(f"{br}-7-old-switch")
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


main()
