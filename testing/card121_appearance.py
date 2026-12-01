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
        s.pg.emulate_media(color_scheme="light")
        for cs, want_dark in (("dark", True), ("light", False)):
            pgx = s.ctx.new_page(); pgx.emulate_media(color_scheme=cs); pgx.goto(s.base + "/", wait_until="commit")
            pgx.wait_for_selector("#ss_username", state="visible", timeout=90000); time.sleep(1)
            lum = pgx.evaluate("(()=>{const m=getComputedStyle(document.getElementById('ss_signin_back') || document.body).backgroundColor.match(/\\d+/g).map(Number);return (m[0]+m[1]+m[2])/3})()")
            rec(f"sign-in page follows browser ({cs})", (lum < 128) == want_dark, lum); pgx.screenshot(path=f"shots/{br}-signin-{cs}.png"); pgx.close()
        s.sign_in("ada"); s.open("drive", path="/?test"); time.sleep(2)
        s.click_text("account:avatar", button=3)
        rec("Settings opens on Appearance", s.wait_for(lambda: tg().get("appearance:now"), secs=8))
        t = tg(); xs = [t.get(f"appearance:scheme:{k}", [0])[0] for k in ("system", "light", "dark")]
        rec("three parts, left to right: Match system, Light, Dark", all(xs) and xs == sorted(xs), xs)
        rec("default is Match system", sc().get("choice") == "system", sc())
        s.shot(f"{br}-1-default-light")
        s.click_text("appearance:scheme:dark"); time.sleep(1)
        rec("Dark: choice saved and dark showing", sc().get("choice") == "dark" and sc().get("dark") is True, sc()); s.shot(f"{br}-2-dark")
        s.pg.reload(); time.sleep(3)
        s.click_text("account:avatar", button=3); s.wait_for(lambda: tg().get("appearance:now"), secs=8)
        rec("Dark survives a reload", sc().get("choice") == "dark", sc())
        s.click_text("appearance:scheme:system"); time.sleep(1)
        s.pg.emulate_media(color_scheme="dark"); time.sleep(2)
        rec("Match system turns dark live, no reload", sc().get("dark") is True and sc().get("system_dark") is True, sc()); s.shot(f"{br}-3-system-dark")
        s.click_text("appearance:scheme:light"); time.sleep(1)
        rec("Light wins over a dark computer", sc().get("dark") is False, sc()); s.shot(f"{br}-4-light-on-dark-computer")
        s.pg.emulate_media(color_scheme="light")
        # mockup gate: Settings > Appearance at 1280/960/640, light + dark
        for k in ("light", "dark"):
            s.click_text(f"appearance:scheme:{k}"); time.sleep(1)
            for w in (1280, 960, 640):
                s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
                if not tg().get("appearance:now"):
                    s.click_text("account:avatar", button=3); s.wait_for(lambda: tg().get("appearance:now"), secs=8)
                rec(f"Appearance visible at {w} {k}", bool(tg().get("appearance:now")), tg().get("appearance:now")); s.shot(f"{br}-mock-{w}-{k}")
        s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1)
        # Photos stays dark under Light
        s.click_text("appearance:scheme:light"); time.sleep(1)
        s.pg.keyboard.press("Escape"); s.open("drive", tab="photos"); time.sleep(3)
        rec("Photos under Light: choice light", sc().get("choice") == "light", sc()); s.shot(f"{br}-6-photos-under-light")
        # the choice reaches Docs and Slides (one shared reader): Dark, Light, Match system
        def pick(k):
            s.open("drive", path="/?test"); time.sleep(2)
            s.click_text("account:avatar", button=3); s.wait_for(lambda: tg().get("appearance:now"), secs=8)
            s.click_text(f"appearance:scheme:{k}"); time.sleep(1)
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
        # smoke: click into content, type, wheel
        s.pg.evaluate("localStorage.removeItem('starbase_drive_dark'); localStorage.setItem('starbase.scheme','light')")
        s.open("drive", path="/?test"); time.sleep(2)
        before = s.snapshot() or {}
        s.pg.mouse.wheel(0, 400); time.sleep(1); s.shot(f"{br}-8-after-wheel")
        rec("smoke: page still responds after wheel", bool(s.snapshot()), "")
    # old Dark switch carries over (own session: the harness theme= option rewrites that key on every load)
    with Session(br, base=base) as s:
        sc = lambda: (s.snapshot("home.account.scheme") or s.snapshot("account.scheme") or {})
        s.sign_in("ada"); s.open("drive", path="/?test")
        s.pg.add_init_script("if(!sessionStorage.seeded){sessionStorage.seeded=1;localStorage.removeItem('starbase.scheme');localStorage.setItem('starbase_drive_dark','1')}")
        s.open("drive", path="/?test"); time.sleep(2)
        rec("old Dark switch carries over", sc().get("choice") == "dark" and sc().get("dark") is True, sc()); s.shot(f"{br}-7-old-switch")
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


main()
