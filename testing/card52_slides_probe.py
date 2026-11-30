"""Probe: Slides Show menus click and Alt+/ with real input (card 52)."""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa
args = sys.argv[1:]
if "--remote" not in args:
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/card52-probe", pyname="p.py", shots_to=None))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1]
with U.Session(br, base=base, outdir="shots", theme="light") as s:
    s.sign_in("ada"); s.open("slides"); time.sleep(3)
    s.pg.keyboard.press("Control+Shift+F"); time.sleep(1)
    sn = s.snapshot() or {}
    print("keys", list(sn)[:30], "compact", sn.get("compact"), (sn.get("shell") or {}).get("compact"))
    t = sn.get("targets") or {}
    print("target", t.get("toolbar:compact"), "viewport", s.pg.viewport_size)
    p = t.get("toolbar:compact")
    s.pg.mouse.click(*p); time.sleep(1.5)
    sn = s.snapshot() or {}
    print("after click compact", sn.get("compact"), (sn.get("shell") or {}).get("compact"), "menus", [k for k in (sn.get("targets") or {}) if k.startswith(("menu","chrome"))])
    s.pg.mouse.click(120, 500); time.sleep(0.5)
    s.pg.keyboard.press("Alt+Slash"); s.pg.mouse.move(700,300); time.sleep(1.5); s.pg.screenshot(path="shots/p.png")
    sn = s.snapshot() or {}
    print("altslash cmdsearch", sn.get("cmdsearch"), (sn.get("shell") or {}).get("cmdsearch"), "palette", sn.get("palette"))
    s.pg.keyboard.press("Alt+/"); time.sleep(1.5)
    sn = s.snapshot() or {}
    print("alt+/ cmdsearch", sn.get("cmdsearch"), (sn.get("shell") or {}).get("cmdsearch"))
