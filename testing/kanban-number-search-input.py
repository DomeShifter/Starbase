#!/usr/bin/env python3
"""Card #120 real-input check: typing a card number (120 or #120) in Kanban search finds that card.
Usage (from a worktree, test server up): python3 testing/kanban-number-search-input.py http://<ready url> [--browser firefox] [--dark] [--narrow]
Steps: sign in as ada, upload a numbered board (as_is=1), open it, click the search box (hook rect),
type with real keys, read the visible cards from the &test hook. Shots: <browser>-<theme>-kns-<query>."""
import os, subprocess, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

BOARD = {"numbering": True, "last_number": 121, "archive": [], "columns": [
    {"name": "Next", "limit": None, "cards": [
        {"title": "Kanban search card by number", "number": 120, "description": "", "label": "", "due": "", "checklist": []},
        {"title": "Card twelve", "number": 12, "description": "", "label": "", "due": "", "checklist": []},
        {"title": "Another card", "number": 121, "description": "mentions 120 in text", "label": "", "due": "", "checklist": []}]},
    {"name": "Done", "limit": None, "cards": [
        {"title": "Old card", "number": 7, "description": "", "label": "", "due": "", "checklist": []}]}]}


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/kns", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


def visible(S):
    """Titles of the cards actually drawn (hook targets kanban:card:<col>:<row>), not the whole board."""
    snap = S.snapshot() or {}
    k = snap.get("kanban") or ui.dig(snap, "home", "kanban") or {}
    cols = k.get("columns") or []
    out = []
    for t in (snap.get("targets") or {}):
        if t.startswith("kanban:card:"):
            c, r = map(int, t.split(":")[2:4]); out.append(cols[c]["cards"][r])
    return sorted(out)


def main():
    import json
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    theme = "dark" if "--dark" in a else "light"
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); S.sign_in("ada"); S.open("drive"); time.sleep(2)
    if theme == "dark":
        S.click_text("account:avatar", button=3)
        S.wait_for(lambda: (S.snapshot().get("targets") or {}).get("appearance:now"), secs=8)
        S.click_text("appearance:now"); S.key("Escape"); time.sleep(1)
    made = S.pg.evaluate("""b => fetch('api/files?name=kns-'+Date.now()+'.kanban&folder=&as_is=1', {method:'POST', body: b}).then(r => r.json())""", json.dumps(BOARD))
    S.open(path=f"/?test&board={made['id']}"); S.wait_for(lambda: len(visible(S)) == 4, secs=30)
    print("all cards:", visible(S), flush=True)
    expect = {"#120": ["Kanban search card by number"], "120": ["Another card", "Kanban search card by number"],
              "#7": ["Old card"], "#12": ["Card twelve"]}
    for q, want in expect.items():
        S.click_text("kanban:search"); S.key("ctrl+a"); S.key("BackSpace")
        subprocess.run(["xdotool", "type", "--delay", "60", q]); time.sleep(1.5)
        got = visible(S); rec(f"search {q!r}", got == want, str(got))
        if q == "#120":
            if "--narrow" in a: S.pg.set_viewport_size({"width": 640, "height": 800}); time.sleep(1.5)
            S.shot(f"{br}-{theme}-kns-120{'-640' if '--narrow' in a else ''}")
            if "--narrow" in a: break
    print(f"{sum(res)}/{len(res)} passed", flush=True)
    sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
