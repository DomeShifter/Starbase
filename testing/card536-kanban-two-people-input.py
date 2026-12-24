#!/usr/bin/env python3
"""Card 536: two people on one Kanban board. Ada's save is refused (Ben saved first) while she types a new name on a card, holds
a card with the mouse, or has a column window or a card open. Her action must reach its own card or column, or close and say so with the
name she typed; nothing else on the board may change, and the page must go on.
Ada uses real mouse and keys. Ben archives cards with real clicks (`CLICK`) or saves a changed board as himself.
How a save meets an open action: her saves are cut off, she changes one card (`zz`), opens the action in the pause between two
tries, Ben saves, and her next try goes through and is refused. `merges` in the page's own state counts that; without it the
case is INVALID. The control shows that a rename does arrive when nothing moved; the last
case is one person alone, for whom nothing may be different.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card536-kanban-two-people-input.py [only=name]
Exit 1 on any FAIL, 3 when the test itself is broken."""
import json, os, secrets, sys, time
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
FAILS = []


# Cuts her saves off inside the page, as a lost connection does; the page's own reads go through.
SHIM = """(() => { const f = window.fetch; window.__cut = false; window.__n = 0; window.fetch = function (r, o) {
 if (window.__cut && ((o && o.method) || (r && r.method)) === 'PUT') { window.__n++; return Promise.reject(new TypeError('cut off')); }
 return f.apply(this, arguments); }; })();"""


def invalid(why): print("INVALID: " + why, flush=True); sys.exit(3)


def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v: return v
        except Exception: pass
        time.sleep(0.15)
    return None


def state(p):
    """The page's own state; an error or no answer within 5 s = the page has stopped."""
    js = "async () => await Promise.race([starsheets.wait(starsheets.state()), new Promise((_, no) => setTimeout(() => no(new Error('no answer')), 5000))])"
    return json.loads(p.evaluate(js)).get("ok") or {}


def kb(p): return (state(p).get("home") or {}).get("kanban") or {}
def targets(p): return state(p).get("targets") or {}


def alive(p):
    try: n = kb(p)["polls"]
    except Exception: return False
    return bool(wait(lambda: kb(p)["polls"] > n, 15))


def at(p, name):
    r = wait(lambda: targets(p).get(name), 15)
    if not r: invalid(f"{name} is not on the page")
    return r[0], r[1]


def click(p, name): p.mouse.click(*at(p, name)); time.sleep(0.4)


def card(uid, title):
    c = {"title": title, "number": None, "description": "", "label": "", "due": "", "checklist": []}
    return {**c, "uid": uid} if uid else c


def column(name, cards=()): return {"name": name, "limit": None, "cards": list(cards)}


def board(ids=True):
    first = [card(i + 1 if ids else 0, t) for i, t in enumerate(("one", "two", "three", "zz"))]
    return [column("To do", first), column("Doing"), column("Done")]


def drop_cards(n): return lambda b: b["columns"][0].update(cards=b["columns"][0]["cards"][n:])
def drop_column(i): return lambda b: b["columns"].pop(i)
def add_top(b): b["columns"][0]["cards"].insert(0, card(77, "ben"))
def move_two(b): b["columns"][2]["cards"].append(b["columns"][0]["cards"].pop(1))
def add_done(b): b["columns"][2]["cards"].append(card(77, "ben"))


CLICK = "archive the card at "
ZZ, NEW = "zz changed", "typed name"
# name, cards have ids, what Ada has open, what Ben does, the columns afterwards, words the note must hold
CASES = [
    ("control: rename, Ben adds a card elsewhere", True, ("rename", 1), add_done, {"To do": ["one", NEW, "three", ZZ], "Doing": [], "Done": ["ben"]}, []),
    ("rename, Ben archives the card above", True, ("rename", 1), CLICK + "0", {"To do": [NEW, "three", ZZ], "Doing": [], "Done": []}, []),
    ("rename, Ben archives that card", True, ("rename", 1), CLICK + "1", {"To do": ["one", "three", ZZ], "Doing": [], "Done": []}, ["archived", NEW]),
    ("rename of a card from before ids", False, ("rename", 1), add_top, None, [NEW]),
    ("held card, Ben removes the cards above", True, ("drag", 2), drop_cards(2), {"To do": [ZZ], "Doing": [], "Done": ["three"]}, []),
    ("held card, Ben archives it", True, ("drag", 2), CLICK + "2", {"To do": ["one", "two", ZZ], "Doing": [], "Done": []}, ["archived"]),
    ("column window, Ben removes another column", True, ("column", 2), drop_column(1), {"To do": ["one", "two", "three", ZZ], NEW: []}, []),
    ("column window, Ben removes that column", True, ("column", 2), drop_column(2), {"To do": ["one", "two", "three", ZZ], "Doing": []}, ["Done", NEW]),
    ("card window, Ben moves that card", True, ("card", 1), move_two, {"To do": ["one", "three", ZZ], "Doing": [], "Done": ["two"]}, []),
]


def main():
    with session(browser=B, verify_theme=False) as s:
        def ctx(user, pw):
            c = s.browser.new_context(color_scheme="light", viewport={"width": 1280, "height": 800})
            c.add_init_script(_store_js(False)); c.add_init_script(SHIM); _login(c, s.base, user, pw); return c
        ca, cb = ctx("ada", "adapassword"), ctx("bob", "bobspassword")
        only = [a[5:] for a in sys.argv[1:] if a.startswith("only=")]
        ran = 0
        for n, (name, ids, (what, place), ben, want, words) in enumerate(CASES):
            if only and not any(o in name for o in only): continue
            ran += 1
            r = ca.request.post(s.base + f"/api/new?kind=board&name={quote(s.unique('c536'))}&folder=&token=r{secrets.token_hex(5)}")
            if not r.ok: invalid(f"new {r.status}")
            fid = r.json()["id"]; api = f"{s.base}/api/files/{fid}"

            def read(c):
                r = c.request.get(api)
                if not r.ok: invalid(f"read {r.status}")
                return r.json(), r.headers["etag"].strip('"')

            def put(c, change):
                for _ in range(5):
                    b, v = read(c); change(b)
                    r = c.request.put(api, data=json.dumps(b), headers={**J, "If-Match": v})
                    if r.ok: return
                invalid(f"save {r.status}")
            put(ca, lambda b: b.update(columns=board(ids)))
            r = ca.request.post(api + "/sharing", headers=J, data=json.dumps({"people": {"bob": "edit"}}))
            if not r.ok: invalid(f"share {r.status}")

            pa = ca.new_page(); s.goto(f"/?test=&board={fid}", page=pa)
            at(pa, "kanban:card:0:3")
            pb = None
            if isinstance(ben, str):
                pb = cb.new_page(); s.goto(f"/?test=&board={fid}", page=pb); at(pb, "kanban:card:0:3")
            pa.bring_to_front()
            # Her saves are cut off; the fourth try is followed by a pause of 16 s, in which she opens the action.
            pa.evaluate("window.__cut = true")
            pa.mouse.dblclick(*at(pa, "kanban:card:0:3")); at(pa, "kanban:inline-title")
            pa.keyboard.press("Control+a"); pa.keyboard.type(ZZ); pa.keyboard.press("Enter")
            tries = lambda: pa.evaluate("window.__n")
            if not wait(lambda: tries() >= 4 and not kb(pa)["pending"], 60):
                s.shot("not-cut-off", page=pa); invalid(f"{name}: her saves were not cut off ({tries()}) {kb(pa)}")
            before = kb(pa)["merges"]
            if what == "rename":
                pa.mouse.dblclick(*at(pa, f"kanban:card:0:{place}")); at(pa, "kanban:inline-title")
                pa.keyboard.press("Control+a"); pa.keyboard.type(NEW)
            elif what == "drag":
                x, y = at(pa, f"kanban:grip:0:{place}"); pa.mouse.move(x, y); pa.mouse.down(); pa.mouse.move(x + 40, y + 10, steps=8)
            elif what == "card": click(pa, f"kanban:expand:0:{place}"); at(pa, "kanban:card-done")
            else:
                click(pa, f"kanban:column-edit:{place}"); click(pa, "kanban:column-name")
                pa.keyboard.press("Control+a"); pa.keyboard.type(NEW)
            if kb(pa)["merges"] != before: invalid(f"{name}: the boards were merged too early")
            if pb:
                pb.bring_to_front(); click(pb, f"kanban:expand:0:{ben[len(CLICK):]}"); click(pb, "kanban:archive-card")
                if not wait(lambda: len(read(cb)[0]["archive"]) == 1, 20): invalid(f"{name}: Ben's click did not archive")
                pa.bring_to_front()
            else: put(cb, ben)
            pa.evaluate("window.__cut = false")

            def merged():
                k = kb(pa); return k["merges"] > before and not k["pending"] and not k["dirty"]
            got = wait(merged, 40); ok, why = True, ""
            if not got and alive(pa): invalid(f"{name}: no refused save {kb(pa).get('merges')}")
            shot = f"{B}-{n}-{what}"
            if got:
                s.shot(shot + "-merged", page=pa)
                open_ = targets(pa)
                if what == "rename" and "kanban:inline-title" in open_:
                    # The box stands on the renamed card's own row, not on the one that has its old place.
                    if want and NEW not in want["To do"]: ok, why = False, "the box is still open, its card has gone"
                    elif want:
                        box, row = at(pa, "kanban:inline-title")[1], at(pa, f"kanban:grip:0:{want['To do'].index(NEW)}")[1]
                        if abs(box - row) > 12: ok, why = False, f"the box is at {box}, its card at {row}"
                    pa.keyboard.press("Enter")
                elif what == "drag":
                    last = max(int(t.rsplit(":", 1)[1]) for t in open_ if t.startswith("kanban:drop:"))
                    x, y = at(pa, f"kanban:drop:{last}"); pa.mouse.move(x, y, steps=8); time.sleep(0.3); pa.mouse.up()
                elif what == "column" and "kanban:column-apply" in open_: click(pa, "kanban:column-apply")
                elif what == "card": click(pa, "kanban:card-done")
                time.sleep(1)
            if not alive(pa): ok, why = False, "the page has stopped"
            else:
                wait(lambda: not kb(pa)["dirty"] and not kb(pa)["pending"], 20)
                note = kb(pa).get("notice") or ""; b = read(ca)[0]
                have = {c["name"]: [k["title"] for k in c["cards"]] for c in b["columns"]}
                if want is None: right = not any(NEW in t for t in have.values()) and "two" in sum(have.values(), [])
                else: right = have == want
                missing = [w for w in words if w not in note]
                right = right and not missing and (bool(note) or not words)
                if not right: ok, why = False, why + f" board {have}, note {note!r}"
                s.shot(shot + "-end", page=pa)
            print(("PASS " if ok else "FAIL ") + f"{B}: {name} {why}", flush=True)
            if not ok: FAILS.append(name)
            pa.close()
            if pb: pb.close()
        name = "alone on a board from before ids: rename, drag, column window"
        if not only or any(o in name for o in only):
            ran += 1
            r = ca.request.post(s.base + f"/api/new?kind=board&name={quote(s.unique('c536'))}&folder=&token=r{secrets.token_hex(5)}")
            if not r.ok: invalid(f"new {r.status}")
            api = f"{s.base}/api/files/{r.json()['id']}"; r = ca.request.get(api); b = r.json(); b["columns"] = board(False)
            if not ca.request.put(api, data=json.dumps(b), headers={**J, "If-Match": r.headers["etag"].strip('"')}).ok: invalid("save")
            pa = ca.new_page(); s.goto(f"/?test=&board={api.rsplit('/', 1)[1]}", page=pa)
            saved = lambda: wait(lambda: not kb(pa)["dirty"] and not kb(pa)["pending"], 20)
            pa.mouse.dblclick(*at(pa, "kanban:card:0:0")); at(pa, "kanban:inline-title")
            pa.keyboard.press("Control+a"); pa.keyboard.type(NEW); pa.keyboard.press("Enter"); time.sleep(0.5); saved()
            pa.mouse.move(*at(pa, "kanban:grip:0:1")); pa.mouse.down(); pa.mouse.move(*at(pa, "kanban:drop:2"), steps=12); time.sleep(0.3); pa.mouse.up()
            time.sleep(0.5); saved()
            click(pa, "kanban:column-edit:1"); click(pa, "kanban:column-name"); pa.keyboard.press("Control+a"); pa.keyboard.type("Busy")
            click(pa, "kanban:column-apply"); time.sleep(0.5); saved()
            have = {c["name"]: [k["title"] for k in c["cards"]] for c in ca.request.get(api).json()["columns"]}
            ok = have == {"To do": [NEW, "three", "zz"], "Busy": [], "Done": ["two"]} and not kb(pa).get("notice")
            print(("PASS " if ok else "FAIL ") + f"{B}: {name} {'' if ok else have}", flush=True)
            if not ok: FAILS.append(name)
        if not ran: invalid("no case ran")
        print(f"{ran - len(FAILS)} of {ran} passed", flush=True)
        sys.exit(1 if FAILS else 0)


main()
