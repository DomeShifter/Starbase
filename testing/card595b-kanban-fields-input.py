#!/usr/bin/env python3
"""Card 595, part 1B: Ada and Bob set up a board's own fields and put tags on cards, with real mouse and keys, on one board.
Cases: a board without fields looks and is saved as before; Ada makes a field and tags with the keyboard and Bob, on his
open page, uses them; a new tag made on a card, Escape closes the list and then the window, a click from the open list
into the title types there; Bob deletes the tag above the lit one while Ada's list is open; both make a tag while Ada's
saves are cut off; Bob changes the board while Ada types a tag's name; deleting a tag and bringing it back; the open list
of a long field in a 1280x800 window; Bob may only look.
Every check of the result reads the stored file. Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox
starbase-browser-kit run JOB testing/card595b-kanban-fields-input.py [only=name]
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
STAGE = {"id": "f1", "name": "Stage", "kind": "select", "front": True, "options": [{"id": "o1", "name": "Building", "colour": 7}, {"id": "o2", "name": "In review", "colour": 9}]}
PLACE = {"id": "f2", "name": "Place", "kind": "multi", "front": True, "options": [{"id": f"p{i}", "name": n, "colour": "none"} for i, n in enumerate(["Drive", "Docs", "Sheets"])]}
FAILS = []


def invalid(why): print("INVALID: " + why, flush=True); sys.exit(3)


class Wrong(Exception): pass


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
def targets(p): return state(p).get("targets") or {}
def there(p, name): return name in targets(p)


def at(p, name):
    """Where a control is, once it stands still."""
    last = [None]
    def still():
        now = targets(p).get(name); same = now and now == last[0]; last[0] = now
        return now if same else None
    r = wait(still, 15)
    if not r: raise Wrong(f"{name} is not on the page; there: {[t for t in targets(p) if t.startswith('kanban')][:60]}")
    return r[0], r[1]


def click(p, name): p.mouse.click(*at(p, name)); time.sleep(0.4)
def open_list(p, name):
    """Click a field's box at its arrow: its middle can be the cross of a tag."""
    x, y = at(p, name); w = state(p)["target_sizes"][name][0]; p.mouse.click(x + w / 2 - 14, y); time.sleep(0.4)
def need(ok, why):
    if not ok: raise Wrong(why)


def card(uid, title, **more): return {"uid": uid, "title": title, "number": uid, "description": "", "label": "", "due": "", "checklist": [], **more}


def main():
    with session(browser=B, verify_theme=False) as s:
        def ctx(user, pw):
            c = s.browser.new_context(color_scheme="light", viewport={"width": 1280, "height": 800})
            c.add_init_script(_store_js(False)); c.add_init_script(SHIM); _login(c, s.base, user, pw); return c
        ca, cb = ctx("ada", "adapassword"), ctx("bob", "bobspassword")
        only = [a[5:] for a in sys.argv[1:] if a.startswith("only=")]
        pages = []

        def read(api):
            r = ca.request.get(api)
            if not r.ok: invalid(f"read {r.status}")
            return r.json(), r.headers["etag"].strip('"')

        def put(api, change):
            for _ in range(8):
                b, v = read(api); change(b)
                r = ca.request.put(api, data=json.dumps(b), headers={**J, **KNOWS, "If-Match": v})
                if r.ok: return
                if r.status not in (409, 412): invalid(f"save {r.status}")
            invalid("refused 8 times")

        def new(fields=None, values=None, bob="edit", people=("ada",)):
            r = ca.request.post(s.base + f"/api/new?kind=board&name={quote(s.unique('c595b'))}&folder=&token=r{secrets.token_hex(5)}")
            if not r.ok: invalid(f"new {r.status}")
            api = f"{s.base}/api/files/{r.json()['id']}"
            def fill(b):
                one = card(1, "one", **({"values": values} if values else {}))
                b["columns"] = [{"name": "To do", "limit": None, "cards": [one, card(2, "two")]}, {"name": "Done", "limit": None, "cards": []}]
                if fields: b["fields"] = fields
            put(api, fill)
            if not ca.request.post(api + "/sharing", headers=J, data=json.dumps({"people": {"bob": bob}})).ok: invalid("share")
            out = [api]
            for who in people:
                p = (ca if who == "ada" else cb).new_page(); pages.append(p)
                s.goto(f"/?test=&board={api.rsplit('/', 1)[1]}", page=p)
                if not wait(lambda: there(p, "kanban:card:0:1"), 40): invalid(f"{who}'s board did not open")
                out.append(p)
            return out

        def saved(p):
            time.sleep(0.6); need(wait(lambda: not kb(p)["dirty"] and not kb(p)["pending"], 40), f"not saved: {kb(p).get('message')} {kb(p).get('notice')}")
        def one(api, uid=1): return next(c for col in read(api)[0]["columns"] for c in col["cards"] if c["uid"] == uid)
        def fields(api): return {f["name"]: f for f in read(api)[0].get("fields") or []}
        def tags(api, field): return [t["name"] for t in fields(api)[field]["options"] if not t.get("deleted")]
        def names(api, field, uid=1):
            f = fields(api)[field]; by = {t["id"]: t["name"] for t in f["options"]}
            return [by.get(i, i) for i in (one(api, uid).get("values") or {}).get(f["id"], [])]
        def soon(fn, want, what):
            got = [None]
            def ok(): got[0] = fn(); return got[0] == want
            need(wait(ok, 40), f"{what}: {got[0]} instead of {want}")
        def open_fields(p): click(p, "kanban:fields"); at(p, "kanban:fields-window")
        def cut(p, on): p.evaluate(f"window.__cut = {'true' if on else 'false'}")

        def without():
            api, p = new(); before = read(api)[0]
            click(p, "kanban:expand:0:0")
            t = targets(p); need(t["kanban:card-label"][1] < t["kanban:card-due"][1] and "kanban:add-field" in t, "Label is not on top, or there is no '+ Add a field'")
            click(p, "kanban:card-title"); p.keyboard.press("End"); p.keyboard.type(" typed"); click(p, "kanban:card-done"); saved(p)
            b = read(api)[0]; need("fields" not in b and "values" not in one(api) and one(api)["title"] == "one typed" and set(b) == set(before), json.dumps(b)[:600])
            open_fields(p); click(p, "kanban:fields-done"); saved(p); need("fields" not in read(api)[0], "looking at the window made fields")

        def set_up():
            api, a, b = new(people=("ada", "bob"))
            open_fields(a); click(a, "kanban:new-field"); a.keyboard.type("Stage"); a.keyboard.press("Enter"); time.sleep(0.5)
            for t in ("Building", "In review"): a.keyboard.type(t); a.keyboard.press("Enter"); time.sleep(0.3)
            click(a, "kanban:tag-colour:Building"); click(a, "kanban:tag-look:Blue"); a.keyboard.press("Escape"); time.sleep(0.4)
            need(kb(a)["fieldsWindow"], "Escape in the colours closed the window")
            click(a, "kanban:fields-done"); saved(a)
            f = fields(api)["Stage"]; need(f["kind"] == "select" and tags(api, "Stage") == ["Building", "In review"] and f["options"][0]["colour"] == 7, str(f))
            need(wait(lambda: kb(b)["fields"], 60), "Bob's page never showed the field")
            click(b, "kanban:expand:0:1"); open_list(b, "kanban:field:Stage"); click(b, "kanban:tag-list:tag:In review")
            soon(lambda: names(api, "Stage", 2), ["In review"], "Bob's pick with the window open"); click(b, "kanban:card-done"); saved(b)
            need(wait(lambda: there(a, "kanban:chip-tag:0:1:In review"), 60), "Ada doesn't see Bob's tag on the card")

        def on_a_card():
            api, p = new([STAGE, PLACE], {"f2": ["p1"]})
            click(p, "kanban:expand:0:0"); open_list(p, "kanban:field:Place"); p.keyboard.type("Drive"); p.keyboard.press("Enter")
            soon(lambda: names(api, "Place"), ["Docs", "Drive"], "found by typing")
            p.keyboard.type("Attic"); p.keyboard.press("Enter"); soon(lambda: names(api, "Place"), ["Docs", "Drive", "Attic"], "made on the card")
            need(tags(api, "Place") == ["Drive", "Docs", "Sheets", "Attic"], str(tags(api, "Place")))
            p.keyboard.press("Escape"); time.sleep(0.4); k = kb(p); need(not k["tagList"] and k["cardDialog"], "Escape: list closed and window open expected")
            open_list(p, "kanban:field:Place"); click(p, "kanban:card-title"); p.keyboard.press("End"); p.keyboard.type(" typed"); saved(p)
            click(p, "kanban:card-done"); saved(p); need(one(api)["title"] == "one typed", one(api)["title"])
            click(p, "kanban:expand:0:0"); open_list(p, "kanban:field:Stage"); p.keyboard.press("Escape"); time.sleep(0.4); p.keyboard.press("Escape"); time.sleep(0.4)
            need(not kb(p)["cardDialog"], "the second Escape closes the window"); need(names(api, "Place") == ["Docs", "Drive", "Attic"], f"tags changed: {names(api, 'Place')}")

        def rows_move():
            api, p = new([PLACE]); click(p, "kanban:expand:0:0"); open_list(p, "kanban:field:Place")
            # Arrows pressed before a slow page has the list open go nowhere.
            need(wait(lambda: kb(p)["tagList"], 40), "the list did not open"); time.sleep(0.6)
            p.keyboard.press("ArrowDown"); time.sleep(0.2); p.keyboard.press("ArrowDown"); time.sleep(0.2)
            time.sleep(0.6)
            put(api, lambda b: b["fields"][0]["options"][0].update(deleted="2026-01-01T00:00:00Z"))
            need(wait(lambda: not there(p, "kanban:tag-list:tag:Drive"), 60), "the change did not arrive with the list open")
            need(kb(p)["tagList"], "the list closed"); p.keyboard.press("Enter"); soon(lambda: names(api, "Place"), ["Docs"], "the lit tag")

        def both_make():
            api, p = new([PLACE]); before = kb(p)["merges"]; cut(p, True)
            click(p, "kanban:expand:0:0"); open_list(p, "kanban:field:Place"); p.keyboard.type("Hers"); p.keyboard.press("Enter")
            if not wait(lambda: p.evaluate("window.__n") >= 1, 40): invalid("her saves were not cut off")
            def his(b): b["fields"][0]["options"].append({"id": "his", "name": "His", "colour": "none"}); b["columns"][0]["cards"][0].setdefault("values", {})["f2"] = ["his"]
            put(api, his); cut(p, False)
            if not wait(lambda: kb(p)["merges"] > before, 60): invalid("no refused save")
            time.sleep(1); saved(p); need(sorted(names(api, "Place")) == ["Hers", "His"] and set(tags(api, "Place")) == {"Drive", "Docs", "Sheets", "Hers", "His"}, f"{names(api, 'Place')} {tags(api, 'Place')}")

        def half_typed():
            api, p = new([PLACE]); open_fields(p); click(p, "kanban:field-open:Place"); click(p, "kanban:add-tag"); p.keyboard.type("Ga")
            def his(b): b["fields"].insert(0, STAGE); b["fields"][1]["options"].pop(0)
            put(api, his); need(wait(lambda: len(kb(p)["fields"]) == 2, 60), "the change did not arrive")
            p.keyboard.type("rage"); time.sleep(0.3); click(p, "kanban:fields-done"); saved(p)
            need(tags(api, "Place") == ["Docs", "Sheets", "Garage"] and tags(api, "Stage") == ["Building", "In review"], str(fields(api)))
            open_fields(p); click(p, "kanban:field-open:Place"); click(p, "kanban:add-tag"); p.keyboard.type("docs"); click(p, "kanban:fields-done")
            need((kb(p)["fieldsWindow"] or {}).get("said", "").startswith("There is already"), "a double name closed the window")
            p.keyboard.type("hop"); click(p, "kanban:fields-done"); saved(p); need(tags(api, "Place")[-1] == "docshop", str(tags(api, "Place")))

        def delete():
            api, p = new([STAGE], {"f1": ["o1"]}); open_fields(p); click(p, "kanban:field-open:Stage"); click(p, "kanban:tag-delete:Building")
            p.keyboard.press("Escape"); time.sleep(0.4); need(kb(p)["fieldsWindow"] and not kb(p)["fieldsWindow"]["asks"], "Escape answers the question only")
            click(p, "kanban:tag-delete:Building"); click(p, "kanban_field_delete:ok"); saved(p)
            need(tags(api, "Stage") == ["In review"] and names(api, "Stage") == ["Building"], "the card must keep it")
            click(p, "kanban:fields-deleted"); click(p, "kanban:restore:Building"); saved(p); need(tags(api, "Stage") == ["Building", "In review"], str(fields(api)))
            # Nothing left under "Deleted": the window is back at the fields, with Stage still open.
            a = at(p, "kanban:tag-grip:Building")
            x, y = at(p, "kanban:tag-row:In review"); p.mouse.move(*a); p.mouse.down(); p.mouse.move(a[0], y, steps=8); p.mouse.move(a[0], y + 12, steps=3); time.sleep(0.2); p.mouse.up(); saved(p)
            need(tags(api, "Stage") == ["In review", "Building"], f"dragged: {tags(api, 'Stage')}")

        def long_list():
            many = {**PLACE, "options": [{"id": f"m{i}", "name": f"Tag {i}", "colour": "none"} for i in range(30)]}
            api, p = new([STAGE, many]); click(p, "kanban:expand:0:0"); open_list(p, "kanban:field:Place"); a = at(p, "kanban:tag-list:tag:Tag 0")
            p.mouse.move(*a); p.mouse.wheel(0, 200); need(wait(lambda: targets(p)["kanban:tag-list:tag:Tag 0"][1] < a[1] - 50, 10), "the wheel doesn't move the list")
            for _ in range(30): p.keyboard.press("ArrowDown"); time.sleep(0.03)
            time.sleep(0.4); box, t = targets(p)["kanban:tag-list"], targets(p)["kanban:tag-list:tag:Tag 29"]
            size = state(p)["target_sizes"]["kanban:tag-list"]; need(abs(t[1] - box[1]) < size[1] / 2 and box[1] + size[1] / 2 <= 800, f"the lit row is out of sight: {t} {box} {size}")
            p.keyboard.press("Enter"); soon(lambda: names(api, "Place"), ["Tag 29"], "the last one")

        def only_look():
            api, b = new([STAGE, PLACE], {"f1": ["o1"], "f2": ["p0"]}, bob="view", people=("bob",))
            before = read(api)[1]; at(b, "kanban:chip-tag:0:0:Building"); need(not there(b, "kanban:board-menu") and not there(b, "kanban:fields"), "there is a board menu or a Fields button")
            click(b, "kanban:expand:0:0"); at(b, "kanban:field:Place:Drive"); need(not there(b, "kanban:add-field"), "there is '+ Add a field'")
            open_list(b, "kanban:field:Place"); open_list(b, "kanban:field:Stage"); click(b, "kanban:field:Place:Drive"); need(not kb(b)["tagList"], "a list opened"); time.sleep(1); need(read(api)[1] == before, "something was saved")

        def from_a_card():
            """Notes half typed, then a new field from the card, on a board with and without fields: back on the same card, nothing lost."""
            for start in (None, [STAGE]):
                api, p = new(start); click(p, "kanban:expand:0:0"); click(p, "kanban:card-description"); p.keyboard.type("half a sent")
                click(p, "kanban:add-field"); at(p, "kanban:new-field-name"); w = kb(p)["fieldsWindow"]; need(w and w["new"] == "", f"not at a new field: {w}")
                p.keyboard.type("Size"); p.keyboard.press("Enter"); time.sleep(0.5); p.keyboard.type("Small"); p.keyboard.press("Enter"); time.sleep(0.4)
                click(p, "kanban:fields-done"); k = kb(p); need(not k["fieldsWindow"] and k["cardDialog"], "Done: the card is not open")
                at(p, "kanban:field:Size"); need(k["richNote"]["plain"].strip() == "half a sent", f"the notes: {k['richNote']['plain']!r}")
                # Escape: the new field first, then the window, and the card stays.
                click(p, "kanban:add-field"); p.keyboard.type("Never"); p.keyboard.press("Escape"); time.sleep(0.4); need(kb(p)["fieldsWindow"], "the first Escape closed the window")
                p.keyboard.press("Escape"); time.sleep(0.4); k = kb(p); need(not k["fieldsWindow"] and k["cardDialog"], "Escape: the window closes, the card stays")
                click(p, "kanban:card-description"); p.keyboard.press("Control+End"); p.keyboard.type("ence"); click(p, "kanban:card-done"); saved(p)
                need(one(api)["description"].strip() == "half a sentence" and tags(api, "Size") == ["Small"] and "Never" not in fields(api), f"{one(api)['description']!r} {fields(api)}")

        def row_above():
            """The row above the board: each button does its own thing, one of Archive and Bin at a time."""
            api, p = new([STAGE])
            click(p, "kanban:archive"); k = kb(p); need(k["archiveOpen"] and not k["binOpen"], "Archive did not open")
            click(p, "kanban:bin"); k = kb(p); need(k["binOpen"] and not k["archiveOpen"], "Bin did not open instead")
            click(p, "kanban:bin"); need(not kb(p)["binOpen"], "Bin did not close")
            click(p, "kanban:board-menu"); click(p, "kanban:numbering"); saved(p); need(read(api)[0].get("numbering") is True, "Number cards")
            ys = [at(p, n)[1] for n in ("kanban:board-name", "kanban:board-menu", "kanban:fields", "kanban:archive", "kanban:bin")]
            need(max(ys) - min(ys) <= 1, f"not on one line: {ys}")

        def signed_out():
            """The sign-in ends with the list open: what is typed then is for the sign-in box, and makes no tag."""
            api = new([PLACE], people=())[0]; own = ctx("ada", "adapassword"); p = own.new_page(); pages.append(p)
            s.goto(f"/?test=&board={api.rsplit('/', 1)[1]}", page=p); need(wait(lambda: there(p, "kanban:card:0:1"), 40), "the board did not open")
            box = lambda: p.evaluate("(() => { const e = document.getElementById('ss_signin_back'); return !!e && getComputedStyle(e).display !== 'none'; })()")
            click(p, "kanban:expand:0:0"); open_list(p, "kanban:field:Place")
            if not own.request.post(s.base + "/api/logout", headers=J, data="{}").ok or own.request.get(api).status != 401: invalid("still signed in")
            p.keyboard.type("Drive"); p.keyboard.press("Enter"); time.sleep(0.3); need(kb(p)["tagList"], "the list closed before the box came")
            if not wait(box, 100): invalid("no sign-in box came")
            time.sleep(1.5); p.keyboard.type("somebody", delay=60); p.keyboard.press("Enter"); time.sleep(0.5)
            got = p.evaluate("document.getElementById('ss_username').value"); need(got == "somebody", f"the box got {got!r}, the list has {kb(p)['tagList']}")
            need(not kb(p)["tagList"], "the list is still open under the box")
            p.fill("#ss_username", "ada"); p.fill("#ss_password", "adapassword"); p.click("#ss_signin_go"); need(wait(lambda: not box(), 40), "the box stays")
            soon(lambda: names(api, "Place"), ["Drive"], "picked before the box"); need(tags(api, "Place") == ["Drive", "Docs", "Sheets"], str(tags(api, "Place")))
            click(p, "kanban:card-done"); saved(p); p.close(); pages.remove(p); own.close()

        def typed_and_left():
            """Words that name no tag, then a click into the notes: the letters go where the click was."""
            api, p = new([PLACE]); click(p, "kanban:expand:0:0"); open_list(p, "kanban:field:Place"); p.keyboard.type("Gar"); time.sleep(0.3)
            click(p, "kanban:card-description"); p.keyboard.type("one"); p.keyboard.press("Enter"); time.sleep(0.4)
            k = kb(p); need(k["tagList"] and "Garone" not in json.dumps(k["tagList"]) and there(p, "kanban:tag-list:create"), f"the words are not asked about: {k['tagList']}")
            click(p, "kanban:card-description"); p.keyboard.type("two"); saved(p); need(not kb(p)["tagList"], "the list is still open")
            click(p, "kanban:card-done"); saved(p); c = one(api)
            need("one" in c["description"] and "two" in c["description"] and tags(api, "Place") == ["Drive", "Docs", "Sheets"], f"{c['description']!r} {tags(api, 'Place')}")

        def typed_and_done():
            api, p = new([PLACE]); click(p, "kanban:expand:0:0"); open_list(p, "kanban:field:Place"); p.keyboard.type("docs"); click(p, "kanban:card-done"); saved(p)
            need(not kb(p)["cardDialog"] and names(api, "Place") == ["Docs"], f"a whole name counts: {names(api, 'Place')}")
            click(p, "kanban:expand:0:0"); open_list(p, "kanban:field:Place"); p.keyboard.type("Gar"); click(p, "kanban:card-done")
            need(kb(p)["cardDialog"] and there(p, "kanban:tag-list:create"), "the card closed over words that name no tag")
            p.keyboard.type("age"); p.keyboard.press("Enter"); soon(lambda: names(api, "Place"), ["Docs", "Garage"], "made after all")
            p.keyboard.type("Zzz"); click(p, "kanban:card-done"); click(p, "kanban:card-done"); saved(p)
            need(not kb(p)["cardDialog"] and "Zzz" not in tags(api, "Place"), "the second Done closes")

        ran = 0
        for name, case in [("a board without fields", without), ("set up by ada, used by bob", set_up), ("tags on a card", on_a_card), ("rows move under the list", rows_move),
                           ("both make a tag", both_make), ("a name half typed", half_typed), ("delete, restore, drag", delete), ("a long list", long_list), ("may only look", only_look), ("a field from a card", from_a_card), ("the row above the board", row_above),
                           ("typed, then into the notes", typed_and_left), ("typed and Done", typed_and_done), ("signed out with the list open", signed_out)]:
            if only and not any(o in name for o in only): continue
            ran += 1; why = ""
            try: case()
            except Wrong as e: why = str(e)
            for i, p in enumerate(pages): s.shot(f"{B}-{ran}-{i}", page=p); p.close()
            pages.clear()
            print(("FAIL " if why else "PASS ") + f"{B}: {name} {why}", flush=True)
            if why: FAILS.append(name)
        if not ran: invalid("no case ran")
        print(f"{ran - len(FAILS)} of {ran} passed", flush=True)
        sys.exit(1 if FAILS else 0)


main()
