#!/usr/bin/env python3
# Last updated: 2026-12-01
"""Real-input check, card 121 (Colour scheme: Match system | Light | Dark). Written, NOT RUN yet (verify helper runs it).
Run: card121_appearance.py http://<host>:<port> --browser chromium|firefox
Snapshot: account.scheme = {choice, system_dark, dark}. Targets: appearance:scheme:system|light|dark, appearance:now."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session


def main():
    a = sys.argv[1:]
    base = a[0]
    br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    with Session(br, base=base, theme="light") as s:
        tg = lambda: s.snapshot("targets") or {}
        sc = lambda: (s.snapshot("home.account.scheme") or s.snapshot("account.scheme") or {})
        s.pg.emulate_media(color_scheme="light")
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
        s.pg.mouse.wheel(0, 300); s.shot(f"{br}-5-after-wheel")
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


main()
