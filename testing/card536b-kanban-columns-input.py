#!/usr/bin/env python3
"""Card 536, part 2: two people change the columns of one Kanban board at the same time. Nothing typed may be lost and a card stays in
the column it was put in. Ada works with real mouse and keys; her saves are cut off inside the page, Ben changes the board, and her next
save is refused (`merges` in the page's own state counts it; without it the case is INVALID). Ben is a second page with real clicks, or a
save over the version he read: with the columns' ids, or without them as a tab from before ids does.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card536b-kanban-columns-input.py [only=name]
Exit 1 on any FAIL, 3 when the test itself is broken."""
import json, os, secrets, sys, time
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
KNOWS = {"X-Kanban-Fields": "1"}
SHIM = """(() => { const f = window.fetch; window.__cut = false; window.__n = 0; window.fetch = function (r, o) { if (window.__cut === 'answer' && ((o && o.method) || (r && r.method)) === 'PUT') { return f.apply(this, arguments).then(() => { window.__n++; throw new TypeError('answer lost'); }); }
 if (window.__cut && ((o && o.method) || (r && r.method)) === 'PUT') { window.__n++; return Promise.reject(new TypeError('cut off')); }
 return f.apply(this, arguments); }; })();"""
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
        ca, cb = ctx("ada", "adapassword"), ctx("bob", "bobspassword")
        only = [a[5:] for a in sys.argv[1:] if a.startswith("only=")]
        ran = 0

        def read(api, c=cb):
            r = c.request.get(api)
            if not r.ok: invalid(f"read {r.status}")
            return r.json(), r.headers["etag"].strip('"')

        def put(api, change, c=cb, old_tab=False):
            for _ in range(8):
                b, v = read(api, c); change(b)
                if old_tab:
                    for col in b["columns"]: col.pop("uid", None)
                r = c.request.put(api, data=json.dumps(b), headers={**J, **({} if old_tab else KNOWS), "If-Match": v})
                if r.ok: return
                if r.status not in (409, 412): invalid(f"save {r.status}")
            invalid("Ben's save was refused 8 times")

        def new(ids=True):
            r = ca.request.post(s.base + f"/api/new?kind=board&name={quote(s.unique('c536b'))}&folder=&token=r{secrets.token_hex(5)}")
            if not r.ok: invalid(f"new {r.status}")
            api = f"{s.base}/api/files/{r.json()['id']}"
            def fill(b):
                b["columns"] = [{"name": n, "limit": None, "cards": k, **({"uid": u} if ids else {})} for u, n, k in
                                ((11, "Ideas", []), (12, "Doing", [card(1, "one"), card(2, "two")]), (13, "Done", []))]
            put(api, fill, c=ca)
            if not ca.request.post(api + "/sharing", headers=J, data=json.dumps({"people": {"bob": "edit"}})).ok: invalid("share")
            return api, page(ca, api)

        def page(c, api):
            p = c.new_page(); s.goto(f"/?test=&board={api.rsplit('/', 1)[1]}", page=p); at(p, "kanban:card:1:1"); return p

        def have(api): return [(c["name"], [k["title"] for k in c["cards"]]) for c in read(api)[0]["columns"]]
        def saved(p): return wait(lambda: not kb(p)["dirty"] and not kb(p)["pending"] and not kb(p)["changedElsewhere"], 40)
        def crossed(p, act, ben):
            """Ada acts while her saves are cut off, Ben changes the board, then her save goes out and is refused."""
            before = kb(p)["merges"]; p.evaluate("window.__cut = true"); act()
            if not wait(lambda: p.evaluate("window.__n") >= 1 and not kb(p)["pending"], 40): invalid("her saves were not cut off")
            ben(); p.evaluate("window.__cut = false")
            if not wait(lambda: kb(p)["merges"] > before and not kb(p)["pending"], 60): invalid(f"no refused save: {kb(p)}")
            time.sleep(1); saved(p)
        def rename(p, i, name):
            click(p, f"kanban:column-edit:{i}"); click(p, "kanban:column-name"); p.keyboard.press("Control+a"); p.keyboard.type(name); click(p, "kanban:column-apply")
        def add(p, i, title):
            click(p, f"kanban:add:{i}"); click(p, "kanban:card-title"); p.keyboard.type(title); click(p, "kanban:card-done")
        def verdict(p, api, want, words=()):
            got, note = have(api), kb(p).get("notice") or ""
            return p, "" if got == want and all(w in note for w in words) and (words or not note) else f"{got} note {note!r}"

        def ben_shuffles(b):
            b["columns"].pop(0); b["columns"].reverse()

        def typed_name():
            api, p = new(); crossed(p, lambda: rename(p, 1, "Busy"), lambda: put(api, ben_shuffles))
            return verdict(p, api, [("Done", []), ("Busy", ["one", "two"])])

        def typed_name_old_tab():
            api, p = new(); crossed(p, lambda: rename(p, 1, "Busy"), lambda: put(api, ben_shuffles, old_tab=True))
            return verdict(p, api, [("Done", []), ("Busy", ["one", "two"])])

        def removed():
            api, p = new(); crossed(p, lambda: add(p, 0, "fresh"), lambda: put(api, lambda b: b["columns"].pop(0)))
            return verdict(p, api, [("Ideas", ["fresh"]), ("Doing", ["one", "two"]), ("Done", [])], ["Ideas", "stays"])

        def dragged():
            api, p = new()
            def drag():
                p.mouse.move(*at(p, "kanban:grip:1:0")); p.mouse.down(); p.mouse.move(*at(p, "kanban:drop:2"), steps=12); time.sleep(0.3); p.mouse.up()
            # An old tab saves each action. Both in ONE save of an empty column can't be told from "removed, and a new one made".
            def named(b): b["columns"][2]["name"] = "Finished"
            def moved(b): b["columns"].insert(0, b["columns"].pop())
            crossed(p, drag, lambda: (put(api, named, old_tab=True), put(api, moved, old_tab=True)))
            return verdict(p, api, [("Finished", ["one"]), ("Ideas", []), ("Doing", ["two"])])

        def two_pages_old_board():
            api, p = new(ids=False); q = page(cb, api); p.bring_to_front()
            def ben(): q.bring_to_front(); rename(q, 2, "Finished"); saved(q); p.bring_to_front()
            crossed(p, lambda: rename(p, 1, "Busy"), ben); q.close()
            why = verdict(p, api, [("Ideas", []), ("Busy", ["one", "two"]), ("Finished", [])])[1]
            ids = [c.get("uid") for c in read(api)[0]["columns"]]
            return p, why or ("" if all(ids) and len(set(ids)) == 3 else f"ids {ids}")

        def old_tab_keeps_ids():
            api, p = new()
            def ben(b): b["columns"][0]["name"] = "Plans"; b["columns"].append({"name": "Later", "limit": None, "cards": []})
            put(api, ben, old_tab=True); ids = [(c.get("uid"), c["name"]) for c in read(api)[0]["columns"]]
            ok = ids[:3] == [(11, "Plans"), (12, "Doing"), (13, "Done")] and ids[3][0] not in (None, 0, 11, 12, 13)
            return p, "" if ok else str(ids)

        def undo_new_card():
            api, p = new(); add(p, 0, "fresh"); saved(p)
            def ben(b): b["columns"][0]["cards"][0]["description"] = "Ben's text"
            put(api, ben)
            if not wait(lambda: kb(p)["polls"] and "kanban:undo" in (state(p).get("targets") or {}), 5): invalid("no Undo")
            click(p, "kanban:undo"); time.sleep(8); saved(p)
            left = [k["description"] for c in read(api)[0]["columns"] for k in c["cards"] if k["title"] == "fresh"]
            return p, "" if left == ["Ben's text"] else str(have(api))

        def lost(first, then, want):
            """Her save arrives, its answer doesn't, and she goes on."""
            api, p = new(ids=False); p.evaluate("window.__cut = 'answer'"); first(p)
            if not wait(lambda: p.evaluate("window.__n") >= 1 and not kb(p)["pending"], 40): invalid("no answer was lost")
            then(p)
            if kb(p)["merges"]: invalid("merged too early")
            p.evaluate("window.__cut = false")
            if not wait(lambda: kb(p)["merges"] >= 1 and not kb(p)["pending"], 90): invalid(f"no merge: {kb(p)}")
            time.sleep(1); saved(p); return verdict(p, api, want)
        def type_on(p, c, i, more):
            click(p, f"kanban:expand:{c}:{i}"); click(p, "kanban:card-title"); p.keyboard.press("End"); p.keyboard.type(more); click(p, "kanban:card-done")

        def lost_new_card():
            return lost(lambda p: add(p, 0, "Buy"), lambda p: type_on(p, 0, 0, " milk"), [("Ideas", ["Buy milk"]), ("Doing", ["one", "two"]), ("Done", [])])

        def lost_rename():
            return lost(lambda p: rename(p, 0, "Busy"), lambda p: rename(p, 0, "Busier"), [("Busier", []), ("Doing", ["one", "two"]), ("Done", [])])

        def alone():
            api, p = new(ids=False); rename(p, 0, "Plans"); time.sleep(1); saved(p); add(p, 0, "fresh"); time.sleep(1); saved(p)
            return verdict(p, api, [("Plans", ["fresh"]), ("Doing", ["one", "two"]), ("Done", [])])

        for name, case in [("typed name, Ben moves and removes", typed_name), ("typed name, Ben has an old tab", typed_name_old_tab),
                           ("new card, Ben removes its column", removed), ("drag, Ben renames and moves the column", dragged),
                           ("two pages on a board from before ids", two_pages_old_board), ("an old tab keeps the ids", old_tab_keeps_ids),
                           ("undo of a new card Ben worked on", undo_new_card), ("answer lost, new card typed on", lost_new_card),
                           ("answer lost, column renamed again", lost_rename), ("control: alone", alone)]:
            if only and not any(o in name for o in only): continue
            ran += 1
            p, why = case()
            s.shot(f"{B}-{ran}", page=p)
            print(("FAIL " if why else "PASS ") + f"{B}: {name} {why}", flush=True)
            if why: FAILS.append(name)
            p.close()
        if not ran: invalid("no case ran")
        print(f"{ran - len(FAILS)} of {ran} passed", flush=True)
        sys.exit(1 if FAILS else 0)


main()
