#!/usr/bin/env python3
"""Real-input check of card 83: Drive's empty pages and the bin's "Delete forever?" dialog.
  drive-empty-bin-input.py http://<host>:<port> --browser chromium|firefox [--user NAME]
Use a user whose Drive is EMPTY for the empty pages (a fresh user), then the script puts one file in the
bin itself (upload via the New menu path is not needed: it uses the API-free route of the test hook only
for state). Steps: empty folder shows "Upload files" + "New folder"; Recent / Starred / search / Bin show
the one empty page (hook: home.empty); with one binned file, Delete forever opens the dialog; Cancel keeps
it; confirm removes it. STARBASE_THEME=dark switches to the dark appearance first.
State: home.empty, home.bin_confirm ("all" or item name), home.bin_count; targets empty:Upload files,
empty:New folder, bin:empty, bin:purge:<name>, confirm:Cancel, confirm:Delete forever."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools")); sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import starbase_ui as ui
RD = "/tmp/drive-empty-bin-input"
FETCH = """async ([method, path]) => { const r = await fetch(path, {method}); return r.status; }"""

def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], RD, pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))

def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); S.sign_in(a[a.index("--user") + 1] if "--user" in a else "ada")
    S.open("drive", path="/?test"); time.sleep(2)
    th = os.environ.get("STARBASE_THEME", "light")
    if th == "dark":
        S.click_text("account:avatar", button=3)
        S.wait_for(lambda: (S.snapshot().get("targets") or {}).get("settings:dark"), secs=8)
        S.click_text("settings:dark"); S.key("Escape"); time.sleep(1)
    tg = lambda: S.snapshot().get("targets") or {}
    call = lambda *a: S.pg.evaluate(FETCH, list(a))
    for f in ("DE83Empty", "DE83Bin"): call("DELETE", f"api/folders?path=ada%2F{f}")
    call("DELETE", "api/bin")  # a clean bin: the empty page needs it empty
    call("POST", "api/folders?path=ada&name=DE83Empty")
    S.hook("home:folder", path="ada/DE83Empty"); S.hook("home:refresh"); time.sleep(1.5)
    empty = lambda: S.snapshot("home.empty")
    def go(q):
        S.key("alt+slash")
        for c in q: S.key(c, settle=0.15)
        S.key("Return"); time.sleep(1.2)
    rec("folder: empty page", empty() == "folder", empty())
    rec("folder: Upload files + New folder", "empty:Upload files" in tg() and "empty:New folder" in tg(), list(tg())[:8])
    S.shot(f"{br}-{th}-empty-folder")
    for q, kind in (("recent", "recent"), ("starred", "starred"), ("shared", "shared")):
        go(q); rec(f"{q}: empty page, no upload button", empty() == kind and "empty:Upload files" not in tg(), empty())
        S.shot(f"{br}-{th}-empty-{q}")
    S.hook("home:search", text="zzqqnomatch"); time.sleep(1.5)
    rec("search no results: empty page", empty() == "search", empty()); S.shot(f"{br}-{th}-empty-search")
    S.hook("home:search", text=""); time.sleep(0.5)
    go("bin"); rec("bin: empty page", empty() == "bin", empty()); S.shot(f"{br}-{th}-empty-bin")
    rec("bin: nothing in it to delete (Empty bin disabled)", S.snapshot("home.bin_count") == 0)
    call("POST", "api/folders?path=ada&name=DE83Bin"); call("DELETE", "api/folders?path=ada%2FDE83Bin")
    S.hook("home:refresh"); go("bin"); time.sleep(1)
    if S.snapshot("home.bin_count"):
        rec("bin has an item", S.snapshot("home.bin_count") == 1, S.snapshot("home.bin_count"))
        S.click_text("bin:empty"); time.sleep(0.6)
        rec("Empty bin opens the dialog", S.snapshot("home.bin_confirm") == "all" and "confirm:Cancel" in tg(), S.snapshot("home.bin_confirm"))
        S.shot(f"{br}-{th}-dialog-all")
        S.click_text("confirm:Cancel"); time.sleep(0.6)
        rec("Empty bin Cancel keeps it", not S.snapshot("home.bin_confirm") and S.snapshot("home.bin_count") == 1)
        name = next(k for k in tg() if k.startswith("bin:purge:"))
        S.click_text(name); time.sleep(0.6)
        rec("Delete forever opens the dialog", S.snapshot("home.bin_confirm") and "confirm:Cancel" in tg(), S.snapshot("home.bin_confirm"))
        S.shot(f"{br}-{th}-dialog")
        S.click_text("confirm:Cancel"); time.sleep(0.6)
        rec("Cancel keeps the item", not S.snapshot("home.bin_confirm") and S.snapshot("home.bin_count") == 1)
        S.click_text(name); time.sleep(0.6); S.click_text("confirm:Delete forever"); time.sleep(1.5)
        rec("red button deletes it", S.snapshot("home.bin_count") == 0 and empty() == "bin")
    call("DELETE", "api/folders?path=ada%2FDE83Empty")
    sys.exit(0 if all(res) else 1)

if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
