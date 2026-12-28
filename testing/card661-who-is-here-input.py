#!/usr/bin/env python3
"""Card 661: the circles of who else has a spreadsheet open, at 1200 px, with 0, 1 and 9 others.
Bob is a real second page; the rest are connections to the real server's live line, each signed in as somebody of their own.
Checked: everybody is there once (a second tab adds nothing), five circles in the order of the names and "+4", the hint opens on
each of them, a role that ada changes reaches her own and bob's page without a reload, and who leaves is gone.
What the hints say is in the pictures (hover-*.png); their words are checked by crates/design/src/ui/people_here_tests.rs.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card661-who-is-here-input.py
Exit 1 on any FAIL, 3 when the test itself is broken."""
import json, os, secrets, sys, time
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
NAMES = ["Cleo Marsh", "Dirk Vane", "Elin Frost", "Finn Oakes", "Gita Lund", "Hugo Pike", "Iris Webb", "Jonas Hale"]
CAN = ["edit", "view", "edit", "comment", "edit", "view", "edit", "view"]
FAILS = []


def invalid(why): print("INVALID: " + why, flush=True); sys.exit(3)


def check(name, ok, seen=""):
    print(f"{'PASS' if ok else 'FAIL'} {B} | {name} | {seen}", flush=True)
    if not ok: FAILS.append(name)


def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        v = fn()
        if v: return v
        time.sleep(0.2)
    return None


def state(p): return json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}


def others(p): return [(o["name"], o.get("can")) for o in state(p).get("people") or []]


def circles(p):
    """The circles and "+N" as they stand, from left to right: name of the target and where."""
    t = {k[5:]: v for k, v in (state(p).get("targets") or {}).items() if k.startswith("here:")}
    return sorted(t.items(), key=lambda kv: kv[1][0])


def main():
    # Chromium without a window: with one, the pointer of the screen itself takes the script's away and no hint opens at all.
    with session(headless=B == "chromium", browser=B, verify_theme=False) as s:
        def ctx(user, pw):
            c = s.browser.new_context(color_scheme="light", viewport={"width": 1200, "height": 800})
            c.add_init_script(_store_js(False)); _login(c, s.base, user, pw); return c

        def openp(c, fid):
            p = c.new_page(); p.hello = None

            def sent(d):
                if isinstance(d, str) and '"hello"' in d: p.hello = d
            p.on("websocket", lambda w: w.on("framesent", sent))
            s.goto(f"/?file={fid}&test", page=p)
            if not wait(lambda: state(p).get("fileId") == fid and state(p).get("live"), 90): invalid("no live connection")
            p.mouse.click(600, 500); return p

        def shot(p, name): p.screenshot(path=os.path.join(s.shots, f"{B}-{name}.png"))

        def hover(p, key, name):
            """Rests on it; whether something opened under it."""
            at = dict(circles(p)).get(key)
            if not at: return False
            p.bring_to_front(); p.mouse.move(600, 500); time.sleep(0.8)
            clip = {"x": max(0, at[0] - 60), "y": at[1] + 17, "width": 120, "height": 40}
            before = p.screenshot(clip=clip); p.mouse.move(at[0], at[1]); time.sleep(1.5)
            opened = p.screenshot(clip=clip) != before
            shot(p, "hover-" + name); return opened

        ca, cb = ctx("ada", "adapassword"), ctx("bob", "bobspassword")
        r = ca.request.post(s.base + f"/api/new?kind=sheet&name={quote(s.unique('c661'))}&folder=&token=r{secrets.token_hex(5)}")
        if not r.ok: invalid(f"new {r.status}")
        fid = r.json()["id"]

        def share(people):
            r = ca.request.post(s.base + f"/api/files/{fid}/sharing", headers=J, data=json.dumps({"people": people}))
            if not r.ok: invalid(f"share {r.status} {r.text()[:200]}")

        # 0 others, also with a second tab of her own
        share({"bob": "view"})
        pa = openp(ca, fid); own = openp(ca, fid); time.sleep(2)
        check("0 others: nothing, her own second tab neither", not others(pa) and not circles(pa), (others(pa), circles(pa)))
        own.close(); shot(pa, "0")

        # 1 other; his role changes while both have it open
        pb = openp(cb, fid)
        one = wait(lambda: others(pa), 20)
        name = one[0][0] if one else "?"
        check("1 other, who may view", one == [(name, "view")] and [k for k, _ in circles(pa)] == ["bob"], (one, circles(pa)))
        check("the hint opens on him", hover(pa, "bob", "1-view"))
        check("the viewer sees her", [c for _, c in others(pb)] == ["edit"] and [k for k, _ in circles(pb)] == ["ada"], others(pb))
        share({"bob": "edit"})
        check("made editor: she hears it", bool(wait(lambda: others(pa) == [(name, "edit")], 20)), others(pa))
        hover(pa, "bob", "1-edit")

        # 9 others: eight more, the first with two tabs
        tag, users = secrets.token_hex(3), []
        for i, n in enumerate(NAMES):
            u, pw = f"{n.split()[0].lower()}{tag}", secrets.token_urlsafe(12)
            r = ca.request.post(s.base + "/api/users", headers=J, data=json.dumps({"username": u, "name": n, "password": pw}))
            if not r.ok: invalid(f"user {r.status} {r.text()[:200]}")
            users.append((u, pw))
        share({"bob": "edit", **{u: c for (u, _), c in zip(users, CAN)}})
        hello = json.loads(pb.hello or "null") or invalid("no hello seen")
        lines = []
        for i, (u, pw) in enumerate(users):
            c = s.browser.new_context(); _login(c, s.base, u, pw); p = c.new_page(); p.goto(s.base + "/api/version")
            for tab in range(2 if i == 0 else 1):
                h = json.loads(json.dumps(hello)); h["c"].update(client=f"c661-{u}-{tab}", page=u); h["c"].pop("have", None)
                got = p.evaluate("""h => new Promise(done => { const w = new WebSocket(location.origin.replace(/^http/, 'ws') + '/api/live');
                    (window.lines ||= []).push(w); w.onopen = () => w.send(h); w.onerror = () => done('error'); w.onclose = () => done('closed');
                    w.onmessage = e => done(typeof e.data === 'string' ? e.data.slice(0, 40) : 'packed'); setTimeout(() => done('nothing'), 15000); })""", json.dumps(h))
                if got in ("error", "closed", "nothing") or "no_access" in got or "reload" in got: invalid(f"{u} did not join: {got}")
            lines.append(p)
        word = {"edit": "edit", "view": "view", "comment": "view"}  # a commenter only views a spreadsheet
        want = sorted([(name, "edit")] + [(n, word[c]) for n, c in zip(NAMES, CAN)], key=lambda x: x[0].lower())
        nine = wait(lambda: len(others(pa)) >= 9 and others(pa), 20) or others(pa)
        check("9 others, each once, with what they may do", nine == want, nine)
        order = [k for k, _ in circles(pa)]
        by = {n: u for (u, _), n in zip(users, NAMES)} | {name: "bob"}
        check("five circles in the order of the names, then the rest", order == [by[n] for n, _ in want[:5]] + ["more"], order)
        shot(pa, "9")
        for i, k in enumerate(order): check(f"9: the hint opens on number {i + 1}", hover(pa, k, f"9-{i + 1}"))
        pb.bring_to_front(); check("bob sees nine too", len(others(pb)) == 9 and len(circles(pb)) == 6, len(others(pb))); shot(pb, "9-bob")

        # one leaves, one loses access
        lines[0].context.close()
        check("who closes both tabs is gone", bool(wait(lambda: NAMES[0] not in [n for n, _ in others(pa)] and len(others(pa)) == 8, 30)), others(pa))
        share({users[1][0]: "remove"})  # the list is merged: left out is not removed
        check("who lost access is gone", bool(wait(lambda: NAMES[1] not in [n for n, _ in others(pa)] and len(others(pa)) == 7, 30)), others(pa))
    print(f"DONE {B}: failed {FAILS}", flush=True)
    sys.exit(1 if FAILS else 0)


main()
