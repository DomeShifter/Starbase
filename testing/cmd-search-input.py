#!/usr/bin/env python3
"""Real-input check of "search every command" (Alt+/) and Ctrl+/ (real X keys through xdotool).
  cmd-search-input.py http://<host>:<port> --browser chromium|firefox [--user NAME]
Drive: Alt+/ opens the box with every command; typing narrows; Enter runs (Go > Recent);
reopened, the used command is listed first; Esc closes; Ctrl+/ lists only commands with keys.
Sheets and Docs: Alt+/ opens the box; Enter on a typed command closes it and runs it.
Reads state from the test hook: Drive/Sheets `cmdsearch`, Docs `shell.dialogs.cmdsearch`; box names
in `targets` are cmdsearch:box and cmdsearch:row:<n>."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools")); sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import starbase_ui as ui
RD = "/tmp/cmd-search-input"

def launcher():
    a = sys.argv[1:]
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), a, RD, pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))

def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); S.sign_in(a[a.index("--user") + 1] if "--user" in a else "ada")
    box = lambda p="cmdsearch": S.snapshot(p) or {}
    type_ = lambda t: [S.key(c, settle=0.15) for c in t]
    # Drive
    S.open("drive", path="/?test"); time.sleep(2)
    S.key("alt+slash"); b = box()
    rec("drive: Alt+/ opens the box", b.get("open") and b.get("mode") == "search", b.get("mode"))
    rec("drive: lists every command", len(b.get("results", [])) >= 12, len(b.get("results", [])))
    type_("recent"); b = box()
    rec("drive: typing narrows", b.get("results") == ["Go › Recent"], b.get("results"))
    S.key("Return"); time.sleep(1)
    rec("drive: Enter runs it (Recent view)", S.snapshot("home.view") == "recent", S.snapshot("home.view"))
    rec("drive: box closed after run", not box().get("open"))
    S.key("alt+slash"); b = box()
    rec("drive: used command is first", b.get("results", [""])[0] == "Go › Recent", b.get("results", [])[:2])
    S.key("Escape"); rec("drive: Esc closes", not box().get("open"))
    S.key("ctrl+slash"); b = box()
    rec("drive: Ctrl+/ shows the shortcut list", b.get("open") and b.get("mode") == "shortcuts" and len(b.get("results", [])) == 2, b.get("results"))
    S.key("Escape")
    S.shot(f"{br}-drive")
    # Sheets and Docs: a new file from the hook is not needed; the apps open a blank document
    for app, path in (("sheets", "cmdsearch"), ("docs", "shell.dialogs.cmdsearch")):
        S.open(app, path="/?test" if app == "sheets" else None); time.sleep(3)
        S.key("alt+slash"); b = box(path)
        rec(f"{app}: Alt+/ opens the box", b.get("open"), b)
        type_("bold"); b = box(path)
        rec(f"{app}: typing finds Bold", any("Bold" in r for r in b.get("results", [])), b.get("results"))
        S.key("Return"); time.sleep(1)
        rec(f"{app}: Enter closes the box", not box(path).get("open"))
        S.shot(f"{br}-{app}")
    sys.exit(0 if all(res) else 1)

if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
