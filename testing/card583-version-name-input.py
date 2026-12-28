#!/usr/bin/env python3
"""Card 583, real input in Slides: the box for a version's name keeps its own Enter and Escape.
 Escape with half a name: the box goes, Version history stays open on the same version, the server has no name
 Enter: the server has the name, Version history stays open on the same version
Args: BASE_URL --browser chromium|firefox [--shots DIR]. Needs starbase_ui.py (~/.claude/tools)."""
import os, re, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa: E402

args = sys.argv[1:]
if "--remote" not in args:
    shots = args[args.index("--shots") + 1] if "--shots" in args else None
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/c583-name", pyname="p.py", shots_to=shots))
base = next(a for a in args if a.startswith("http")).rstrip("/")
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
fails, ran = [], 0


def check(name, ok, detail=""):
    global ran
    ran += 1
    print(("PASS " if ok else "FAIL ") + f"[{br}] {name}" + ("" if ok else f" ({str(detail)[:400]})"), flush=True)
    if not ok:
        fails.append(name)


with U.Session(br, base=base, outdir="shots") as s:
    s.base = base  # plain http, as people have it
    s.sign_in("ada")
    s.open("slides")
    targets = lambda: s.snapshot("targets") or {}  # noqa: E731
    history = lambda: (s.snapshot("shell") or {}).get("history") or {}  # noqa: E731
    s.need(s.wait_for(lambda: "save-icon" in targets(), 30), "the presentation is open")
    s.hook("insert.textBox", rect=[100, 100, 300, 40], text="NEWEST")
    s.need(s.wait_for(lambda: not s.snapshot("dirty"), 40), "it is saved")
    fid = re.search(r"[?&#/](?:id=|file=)?([0-9a-zA-Z_-]{8,})(?:$|[&#?])", s.pg.url)
    s.need(fid, "the file's number is in the address", s.pg.url)
    versions = lambda: s.ctx.request.get(f"{base}/api/files/{fid.group(1)}/versions")  # noqa: E731
    s.need(s.wait_for(lambda: versions().status == 200 and versions().json(), 40), "the server has an older version", versions().text())
    s.click_text("save-icon")
    # An older version, the lowest row: the server's list doesn't have the current one.
    menus = lambda: sorted((at[1], t) for t, at in targets().items() if t.startswith("history:menu-"))  # noqa: E731
    s.need(s.wait_for(lambda: len(menus()) > 1, 20), "Version history is open, with an older version")

    def name_it(words):
        s.click_text(menus()[-1][1])
        s.need(s.wait_for(lambda: "history:menu:name" in targets(), 10), "the version's menu")
        s.click_text("history:menu:name")
        s.need(s.wait_for(lambda: "history:name-field" in targets(), 10), "the box for the name")
        s.pg.wait_for_timeout(500)
        s.pg.keyboard.type(words, delay=60)
        s.pg.wait_for_timeout(500)

    page = history().get("page")
    name_it("Half a na")
    s.shot(f"{br}-name-typed")
    s.pg.keyboard.press("Escape"); s.pg.wait_for_timeout(1500)
    check("Escape: the box is gone", "history:name-field" not in targets())
    check("Escape: Version history stays, on the same page", "history:close" in targets() and history().get("page") == page, history())
    check("Escape: no name is sent", "Half a na" not in versions().text(), versions().text())
    name_it("Before the trip")
    s.pg.keyboard.press("Enter"); s.pg.wait_for_timeout(1000)
    check("Enter: the server has the name", s.wait_for(lambda: "Before the trip" in versions().text(), 15), versions().text())
    check("Enter: Version history stays, on the same page", "history:close" in targets() and history().get("page") == page, history())
    check("Enter: the box is gone", "history:name-field" not in targets())
    s.shot(f"{br}-named")
print(f"{ran} checks, " + ("ALL PASS" if not fails else f"{len(fails)} FAIL: {fails}"), flush=True)
sys.exit(1 if fails or not ran else 0)
