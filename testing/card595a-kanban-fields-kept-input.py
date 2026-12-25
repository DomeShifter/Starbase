#!/usr/bin/env python3
"""Card 595, part 1A: a tool sets a board's Select field "Stage" through the server while Ada works on the same card.
Neither may lose the other's change. Ada uses real mouse and keys; the tool is a second signed-in client that reads the
board, changes one value and saves it over the version it read (again when the server refuses).
Cases: Ada types in the open card, her save goes through / is refused; she drags the card, her save is refused; she
presses Undo after the tool's change; an old tab (no header) saves the board without fields; a board without fields.
How a save is made to be refused: her saves are cut off inside the page, the tool saves, then her saves go through again;
`merges` in the page's own state counts it, and without it the case is INVALID.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card595a-kanban-fields-kept-input.py [only=name]
Exit 1 on any FAIL, 3 when the test itself is broken."""
import json, os, secrets, sys, time
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
KNOWS = {"X-Kanban-Fields": "1"}
SHIM = """(() => { const f = window.fetch; window.__cut = false; window.__n = 0; window.fetch = function (r, o) {
 if (window.__cut && ((o && o.method) || (r && r.method)) === 'PUT') { window.__n++; return Promise.reject(new TypeError('cut off')); }
 return f.apply(this, arguments); }; })();"""
FIELDS = [{"id": "f1", "name": "Stage", "kind": "select", "options": [{"id": "o1", "name": "building"}, {"id": "o2", "name": "in review"}]}]
FAILS = []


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
    js = "async () => await Promise.race([starsheets.wait(starsheets.state()), new Promise((_, no) => setTimeout(() => no(new Error('no answer')), 5000))])"
    return json.loads(p.evaluate(js)).get("ok") or {}


def kb(p): return (state(p).get("home") or {}).get("kanban") or {}


def at(p, name):
    r = wait(lambda: (state(p).get("targets") or {}).get(name), 15)
    if not r: invalid(f"{name} is not on the page")
    return r[0], r[1]


def click(p, name): p.mouse.click(*at(p, name)); time.sleep(0.4)


def card(uid, title, **more): return {"uid": uid, "title": title, "number": uid, "description": "", "label": "", "due": "", "checklist": [], **more}


def main():
    with session(browser=B, verify_theme=False) as s:
        def ctx(user, pw):
            c = s.browser.new_context(color_scheme="light", viewport={"width": 1280, "height": 800})
            c.add_init_script(_store_js(False)); c.add_init_script(SHIM); _login(c, s.base, user, pw); return c
        ca, tool = ctx("ada", "adapassword"), ctx("bob", "bobspassword")
        only = [a[5:] for a in sys.argv[1:] if a.startswith("only=")]
        ran = 0

        def read(api, c=tool):
            r = c.request.get(api)
            if not r.ok: invalid(f"read {r.status}")
            return r.json(), r.headers["etag"].strip('"')

        def put(api, change, headers=KNOWS, c=tool):
            for _ in range(8):
                b, v = read(api, c); change(b)
                r = c.request.put(api, data=json.dumps(b), headers={**J, **headers, "If-Match": v})
                if r.ok: return
                if r.status not in (409, 412): invalid(f"save {r.status}")
            invalid("the tool's save was refused 8 times")

        def new(fields):
            r = ca.request.post(s.base + f"/api/new?kind=board&name={quote(s.unique('c595'))}&folder=&token=r{secrets.token_hex(5)}")
            if not r.ok: invalid(f"new {r.status}")
            api = f"{s.base}/api/files/{r.json()['id']}"
            def fill(b):
                b["columns"] = [{"name": "To do", "limit": None, "cards": [card(1, "one"), card(2, "two")]}, {"name": "Done", "limit": None, "cards": []}]
                if fields:
                    b["fields"] = FIELDS; b["columns"][0]["cards"][0]["values"] = {"f1": ["o1"]}
            put(api, fill, c=ca)
            if not ca.request.post(api + "/sharing", headers=J, data=json.dumps({"people": {"bob": "edit"}})).ok: invalid("share")
            p = ca.new_page(); s.goto(f"/?test=&board={api.rsplit('/', 1)[1]}", page=p); at(p, "kanban:card:0:1")
            return api, p

        def cards(b): return {c["title"]: (col["name"], c) for col in b["columns"] for c in col["cards"]}
        def set_stage(b):
            for col in b["columns"]:
                for c in col["cards"]:
                    if c["uid"] == 1: c.setdefault("values", {})["f1"] = ["o2"]
        def saved(p): return wait(lambda: not kb(p)["dirty"] and not kb(p)["pending"] and not kb(p)["changedElsewhere"], 40)
        def cut(p, on): p.evaluate(f"window.__cut = {'true' if on else 'false'}")
        def cut_off(p):
            if not wait(lambda: p.evaluate("window.__n") >= 1 and not kb(p)["pending"], 40): invalid("her saves were not cut off")
        def merged(p, before):
            if not wait(lambda: kb(p)["merges"] > before and not kb(p)["pending"], 60): invalid(f"no refused save: {kb(p)}")
        def type_title(p, text):
            click(p, "kanban:expand:0:0"); click(p, "kanban:card-title"); p.keyboard.press("End"); p.keyboard.type(text)

        def stage_in(b, title, column, stage):
            col, c = cards(b).get(title, (None, {}))
            ok = col == column and (c.get("values") or {}).get("f1") == stage and b.get("fields") == FIELDS and len(cards(b)) == 2
            return "" if ok else f"{title!r} not in {column} with {stage}: {json.dumps(b)[:900]}"

        def typing():
            api, p = new(True); type_title(p, " typed"); put(api, set_stage); p.keyboard.type(" more", delay=60); time.sleep(1); saved(p)
            click(p, "kanban:card-done"); time.sleep(1); saved(p)
            return p, stage_in(read(api)[0], "one typed more", "To do", ["o2"])

        def typing_refused():
            api, p = new(True); before = kb(p)["merges"]; cut(p, True); type_title(p, " typed"); cut_off(p)
            put(api, set_stage); p.keyboard.type(" more"); cut(p, False); merged(p, before)
            p.keyboard.type(" end"); time.sleep(1); saved(p); click(p, "kanban:card-done"); time.sleep(1); saved(p)
            return p, stage_in(read(api)[0], "one typed more end", "To do", ["o2"])

        def drag_refused():
            api, p = new(True); before = kb(p)["merges"]; cut(p, True)
            p.mouse.move(*at(p, "kanban:grip:0:0")); p.mouse.down(); p.mouse.move(*at(p, "kanban:drop:1"), steps=12); time.sleep(0.3); p.mouse.up()
            cut_off(p); put(api, set_stage); cut(p, False); merged(p, before); saved(p)
            return p, stage_in(read(api)[0], "one", "Done", ["o2"])

        def undo():
            api, p = new(True); type_title(p, " typed"); time.sleep(1); saved(p); click(p, "kanban:card-done")
            if not wait(lambda: cards(read(api)[0]).get("one typed"), 20): invalid("the title was not saved")
            put(api, set_stage); click(p, "kanban:undo"); time.sleep(1); saved(p)
            wait(lambda: "one" in cards(read(api)[0]), 20)
            return p, stage_in(read(api)[0], "one", "To do", ["o2"])

        def old_tab():
            api, p = new(True)
            def strip(b):
                b.pop("fields", None)
                for col in b["columns"]:
                    for c in col["cards"]: c.pop("values", None)
                b["columns"][0]["cards"][1]["title"] = "two, old tab"
            put(api, strip, {}); why = stage_in(read(api)[0], "one", "To do", ["o1"])
            return p, why or ("" if "two, old tab" in cards(read(api)[0]) else "the old tab's edit is gone")

        def without():
            api, p = new(False); type_title(p, " typed"); time.sleep(1); saved(p); click(p, "kanban:card-done"); time.sleep(1); saved(p)
            b = read(api)[0]; c = cards(b).get("one typed", (None, {}))[1]
            ok = c and "fields" not in b and not any("values" in k for _, k in cards(b).values()) and (c.get("changed") or {}).get("by") == "ada"
            return p, "" if ok else json.dumps(b)[:900]

        for name, case in [("typing, the tool saves", typing), ("typing, her save is refused", typing_refused), ("drag, her save is refused", drag_refused),
                           ("undo after the tool", undo), ("an old tab saves", old_tab), ("a board without fields", without)]:
            if only and not any(o in name for o in only): continue
            ran += 1
            p, why = case()
            notice = kb(p).get("notice")
            s.shot(f"{B}-{ran}", page=p)
            print(("FAIL " if why else "PASS ") + f"{B}: {name} {why} {'note: ' + notice if notice else ''}", flush=True)
            if why: FAILS.append(name)
            p.close()
        if not ran: invalid("no case ran")
        print(f"{ran - len(FAILS)} of {ran} passed", flush=True)
        sys.exit(1 if FAILS else 0)


main()
