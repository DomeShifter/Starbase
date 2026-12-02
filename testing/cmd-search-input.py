#!/usr/bin/env python3
"""Real-input check of "search every command" (Alt+/) and Ctrl+/ (real X keys through xdotool).
  cmd-search-input.py http://<host>:<port> --browser chromium|firefox [--user NAME]
Drive: Alt+/ opens the box with every command; typing narrows; Enter runs (Go > Recent);
reopened, the used command is listed first; Esc closes; Ctrl+/ lists only commands with keys.
STARBASE_THEME=dark: Drive only (box screenshot), Sheets/Docs are light only.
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
    type_ = lambda t: [S.key("space" if c == " " else c, settle=0.15) for c in t]
    # Drive
    S.open("drive", path="/?test"); time.sleep(2)
    if os.environ.get("STARBASE_THEME") == "dark":  # the real switch: right-click avatar -> "Dark appearance"
        S.click_text("account:avatar", button=3)
        S.wait_for(lambda: (S.snapshot().get("targets") or {}).get("appearance:now"), secs=8)
        S.click_text("appearance:now"); S.key("Escape"); time.sleep(1)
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
    v0 = S.snapshot("home.view")
    S.key("alt+slash"); type_("forward"); b = box(); S.key("Return"); time.sleep(1)
    rec("drive: greyed 'Go › Forward' refuses to run", box().get("open") and S.snapshot("home.view") == v0, (b.get("results"), S.snapshot("home.view")))
    S.key("Escape")
    S.key("ctrl+slash"); b = box()
    rec("drive: Ctrl+/ shows the shortcut list", b.get("open") and b.get("mode") == "shortcuts" and len(b.get("results", [])) == 2, b.get("results"))
    S.key("Escape")
    S.key("alt+slash"); time.sleep(0.5)
    if (S.snapshot().get("targets") or {}).get("cmdsearch:row:2"):  # moving the pointer over row 2 picks it
        x, y = S._locate("cmdsearch:row:2"); S._at(x, y); S._at(x + 6, y); time.sleep(0.4)
        rec("drive: moving the pointer over a row picks it", box().get("pick") == 2, box().get("pick"))
    S.shot(f"{br}-drive-box-{os.environ.get('STARBASE_THEME', 'light')}"); S.key("Escape")
    if os.environ.get("STARBASE_THEME") == "dark":
        sys.exit(0 if all(res) else 1)  # Sheets/Docs: light only
    # Sheets: commands really run, typing is not eaten, focus returns
    def run_cmd(path, q):
        S.key("alt+slash"); type_(q); b = box(path); r = b.get("results", [])
        S.key("Return"); time.sleep(1); return r
    S.open("sheets", path="/?new=1&test"); time.sleep(3)
    S.hook("selection.set", range="B2"); time.sleep(0.5)
    r = run_cmd("cmdsearch", "bold")
    rec("sheets: 'bold' finds Bold", any("Bold" in x for x in r), r)
    rec("sheets: Enter applied bold to B2", S.snapshot("format.bold") is True, S.snapshot("format"))
    rows0 = S.snapshot("grid.rows")
    r = run_cmd("cmdsearch", "insert row")
    rec("sheets: 'insert row' finds a row command", any("row" in x.lower() for x in r), r)
    rows1 = S.snapshot("grid.rows")
    rec("sheets: a row was really inserted", rows1 == rows0 + 1, (rows0, rows1))
    # Alt+/ while typing in a cell: no "/" typed, typing continues after Esc
    S.hook("selection.set", range="D4"); time.sleep(0.5)
    for c in "hi": S.key(c, settle=0.2)
    S.key("alt+slash"); b = box()
    rec("sheets: Alt+/ opens while a cell is being typed", b.get("open"), b)
    S.key("Escape"); rec("sheets: Esc closes the box", not box().get("open"))
    for c in "yo": S.key(c, settle=0.2)
    S.key("Return"); time.sleep(1)
    d4 = []
    for cellref in ("D4", "D5"):
        S.hook("selection.set", range=cellref); time.sleep(0.5); d4.append(S.snapshot("cell.input"))
    # The half-typed cell stays open under the box; after Esc the cell editor gets the keyboard back
    # (crates/cmdsearch give_back), so "yo" carries on the same edit: D4 = "hiyo", as in Google Sheets.
    rec("sheets: half-typed text kept, no '/' typed", d4[0].startswith("hi") and not any("/" in (x or "") for x in d4), d4)
    rec("sheets: keys after Esc reach the cell without a click", d4[0] == "hiyo", d4)
    S.key("alt+slash"); type_("share"); r = box().get("results", []); S.key("Escape")
    print("INFO sheets 'share' ->", r, flush=True)
    S.shot(f"{br}-sheets")
    # Docs
    S.open("docs", path="/docs/?new=1&test"); time.sleep(3)
    path = "shell.dialogs.cmdsearch"
    S.key("alt+slash"); b = box(path)
    rec("docs: Alt+/ opens the box", b.get("open"), b)
    type_("bold"); b = box(path); rec("docs: typing finds Bold", any("Bold" in x for x in b.get("results", [])), b.get("results"))
    S.key("Escape"); rec("docs: Esc closes", not box(path).get("open"))
    S.click_xy(650, 450); time.sleep(0.5)
    for c in "ab": S.key(c, settle=0.2)
    S.key("alt+slash"); S.key("Escape")
    for c in "cd": S.key(c, settle=0.2)
    txt = repr(S.snapshot("text") or S.snapshot("doc") or "")
    rec("docs: typed text kept, no '/' typed", txt.startswith("'ab") and "/" not in txt, txt[:120])
    rec("docs: keys after Esc reach the page without a click", "abcd" in txt, txt[:120])
    type_("") ; S.key("alt+slash"); type_("bold"); S.key("Return"); time.sleep(1)
    rec("docs: Enter closes the box", not box(path).get("open"))
    S.shot(f"{br}-docs")
    sys.exit(0 if all(res) else 1)

if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
