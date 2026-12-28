#!/usr/bin/env python3
"""Card 661: who else has a document or presentation open, and "Ada is editing this too", at 1200 px, with 0, 1 and 9 others.
Ada and Bob are real pages, each in their own window; the other eight hold a line to the real server's /api/here, each signed in as
somebody of their own. Ada types with the keyboard; what is checked is what Bob's page shows and what the server sent it.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card661-docs-slides-input.py [docs|slides]
Exit 1 on any FAIL, 3 when the test itself is broken."""
import json, os, secrets, sys, time
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
NAMES = ["Cleo Marsh", "Dirk Vane", "Elin Frost", "Finn Oakes", "Gita Lund", "Hugo Pike", "Iris Webb", "Jonas Hale"]
CAN = ["edit", "view", "edit", "comment", "edit", "view", "edit", "view"]
HOOK = {"docs": "stardocs", "slides": "starslides"}
COPY = " If you both type, one of you may get a copy."
FAILS, PAGE = [], []


def invalid(why): print("INVALID: " + why, flush=True); sys.exit(3)


def check(name, ok, seen=""):
    print(f"{'PASS' if ok else 'FAIL'} {B} | {name} | {seen}", flush=True)
    if not ok: FAILS.append(name)


def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        v = fn()
        if v: return v
        PAGE[0].wait_for_timeout(200)  # (time.sleep would keep back what the browser tells)
    return None


def run(s, app):
    def ctx(user, pw):
        c = s.browser.new_context(color_scheme="light", viewport={"width": 1200, "height": 800})
        c.add_init_script(_store_js(False)); _login(c, s.base, user, pw); return c

    def state(p):
        got = p.evaluate(f"async () => {{ const h = window.{HOOK[app]}; return h ? await h.wait(h.state()) : null }}")
        got = json.loads(got) if isinstance(got, str) else got
        return (got or {}).get("ok") or {}

    def here(p): return state(p).get("here") or {"people": [], "words": None}

    def others(p): return [tuple(x) for x in here(p)["people"]]

    def at(p, start):
        t = state(p).get("targets") or {}
        return sorted(((k, v) for k, v in t.items() if k.startswith(start)), key=lambda kv: kv[1][0])

    def circles(p): return [k[5:] for k, _ in at(p, "here:") if not k.startswith("here:bar")]

    def openp(c, fid):
        p = c.new_page(); p.got, p.asked, p.lines = [], [], 0; PAGE[:] = [p]

        def line(w):
            if not w.url.endswith("/api/here"): return
            p.lines += 1; w.on("framereceived", lambda d: p.got.append(d if isinstance(d, str) else d.decode()))
        p.on("websocket", line); p.on("request", lambda r: p.asked.append(r.url))
        s.goto(f"/{app}/?file={fid}&test", page=p)
        if not wait(lambda: any('"people"' in g for g in p.got), 90): invalid(f"{app}: no line to /api/here ({p.lines})")
        return p

    def shot(p, name): p.bring_to_front(); time.sleep(0.5); p.screenshot(path=os.path.join(s.shots, f"{B}-{app}-{name}.png"))

    def types(p, text):
        p.bring_to_front()
        if app == "docs": p.mouse.click(600, 330)
        else:  # a new presentation is empty: a text box first
            p.mouse.click(308, 92); p.wait_for_timeout(300); p.mouse.move(400, 300); p.mouse.down()
            p.mouse.move(700, 380, steps=8); p.mouse.up()
        time.sleep(0.8); p.keyboard.type(text, delay=30)

    ca, cb = ctx("ada", "adapassword"), ctx("bob", "bobspassword")
    kind = {"docs": "doc", "slides": "slides"}[app]
    r = ca.request.post(s.base + f"/api/new?kind={kind}&name={quote(s.unique('c661'))}&folder=&token=r{secrets.token_hex(5)}")
    if not r.ok: invalid(f"new {r.status}")
    fid = r.json()["id"]

    def share(people):
        r = ca.request.post(s.base + f"/api/files/{fid}/sharing", headers=J, data=json.dumps({"people": people}))
        if not r.ok: invalid(f"share {r.status} {r.text()[:200]}")

    # 0 others
    share({"bob": "view"})
    pa = openp(ca, fid); own = openp(ca, fid); pa.wait_for_timeout(2000)
    check(f"{app}: 0 others: nothing, her own second tab neither", not others(pa) and not circles(pa), (others(pa), circles(pa)))
    own.close(); PAGE[:] = [pa]; shot(pa, "0")

    # 1 other, a viewer: he sees that she edits, but isn't warned: he can't type
    pb = openp(cb, fid)
    one = wait(lambda: others(pa), 20)
    bob = one[0][0] if one else "?"
    ada = (wait(lambda: others(pb), 20) or [("?", "")])[0][0]
    check(f"{app}: 1 other, who may view", one == [(bob, "view")] and circles(pa) == ["bob"], (one, circles(pa)))
    check(f"{app}: he sees her, and nobody is called editing yet", others(pb) == [(ada, "edit")] and circles(pb) == ["ada"], others(pb))
    types(pa, "Hello ")
    check(f"{app}: she types: her circle says editing", bool(wait(lambda: others(pb) == [(ada, "editing")], 15)), others(pb))
    time.sleep(1); check(f"{app}: a viewer isn't warned", not at(pb, "here:bar"), at(pb, "here:bar"))
    shot(pb, "1-viewer")

    # Made editor: her page hears it at once; his opens for editing when loaded again, and warns. The x takes it away until she stops
    share({"bob": "edit"})
    check(f"{app}: made editor: she hears it", bool(wait(lambda: others(pa) == [(bob, "edit")], 20)), others(pa))
    n = len(pb.got); pb.reload()
    if not wait(lambda: any('"people"' in g for g in pb.got[n:]), 90): invalid(f"{app}: no line after loading again")
    types(pa, "again "); pb.bring_to_front()
    check(f"{app}: he is warned", bool(wait(lambda: at(pb, "here:bar"), 30)) and here(pb)["words"] == f"{ada} is editing this too.{COPY}", here(pb))
    check(f"{app}: she isn't, he only reads", here(pa)["words"] is None, here(pa))
    shot(pb, "1-warned")
    x = dict(at(pb, "here:bar")).get("here:bar-close")
    if x: pb.mouse.click(*x)
    check(f"{app}: the x takes the line away", bool(x) and bool(wait(lambda: not at(pb, "here:bar"), 10)), at(pb, "here:bar"))
    t0 = time.time(); stopped = wait(lambda: others(pb) == [(ada, "edit")], 100)
    check(f"{app}: she stops: can edit again within about a minute", bool(stopped), f"after {time.time() - t0:.0f} s, {others(pb)}")
    types(pa, "more "); pb.bring_to_front()
    check(f"{app}: she starts again: warned again", bool(wait(lambda: at(pb, "here:bar"), 30)), here(pb))
    print("SENT", next(g for g in reversed(pb.got) if '"people"' in g), flush=True)

    # 9 others
    tag, users = secrets.token_hex(3), []
    for n in NAMES:
        u, pw = f"{n.split()[0].lower()}{tag}", secrets.token_urlsafe(12)
        r = ca.request.post(s.base + "/api/users", headers=J, data=json.dumps({"username": u, "name": n, "password": pw}))
        if not r.ok: invalid(f"user {r.status} {r.text()[:200]}")
        users.append((u, pw))
    share({"bob": "edit", **{u: c for (u, _), c in zip(users, CAN)}})
    lines = []
    for u, pw in users:
        c = s.browser.new_context(); _login(c, s.base, u, pw); p = c.new_page(); p.goto(s.base + "/api/version")
        got = p.evaluate("""h => new Promise(done => { const w = new WebSocket(location.origin.replace(/^http/, 'ws') + '/api/here');
            window.line = w; w.onopen = () => w.send(h); w.onclose = () => done('closed'); w.onmessage = e => done(e.data);
            setTimeout(() => done('nothing'), 15000); })""", json.dumps({"here": 1, "file": fid, "page": "c661" + u, "as": u}))
        if '"people"' not in got: invalid(f"{u} did not join: {got}")
        lines.append(p)
    said = lambda l: [(n, "edit" if c == "editing" else c) for n, c in l]
    want = sorted([(bob, "edit")] + list(zip(NAMES, CAN)), key=lambda x: x[0].lower())
    nine = wait(lambda: len(others(pa)) >= 9 and others(pa), 20) or others(pa)
    check(f"{app}: 9 others, each once, by name, with what they may do", said(nine) == want, nine)
    by = {n: u for (u, _), n in zip(users, NAMES)} | {bob: "bob"}
    check(f"{app}: five circles, then the rest", circles(pa) == [by[n] for n, _ in want[:5]] + ["more"], circles(pa))
    shot(pa, "9")
    for u, i in (("bob", 1), ("more", 6)):
        spot = dict(at(pa, "here:")).get("here:" + u)
        if spot: pa.mouse.move(600, 500); time.sleep(0.8); pa.mouse.move(*spot); time.sleep(1.5); shot(pa, f"9-hint-{i}")
    for p in lines[:2]: p.evaluate("line.send('{\"typing\":true}')")
    pb.bring_to_front(); shot(pb, "9-bob")

    # Bob loses access: told so, and nothing after it
    for p in lines: p.context.close()
    check(f"{app}: who closes the page is gone", bool(wait(lambda: len(others(pa)) == 1, 30)), others(pa))
    share({"bob": "remove"})
    check(f"{app}: he is told he lost access", bool(wait(lambda: '"no_access"' in pb.got[-1], 20)), pb.got[-1][:80])
    n = len(pb.got); types(pa, "secret "); pa.wait_for_timeout(3000)
    check(f"{app}: and nothing more", len(pb.got) == n, pb.got[n:])
    check(f"{app}: his page shows nobody", not others(pb) and not at(pb, "here:"), others(pb))
    check(f"{app}: she sees him gone", not others(pa), others(pa))

    # What a page left open asks for
    pa.bring_to_front(); time.sleep(5); pa.asked.clear(); n0 = pa.lines; pa.wait_for_timeout(60000)
    kinds = {}
    for u in pa.asked:
        u = u.split("?")[0].replace(s.base, "").replace(fid, "<id>"); kinds[u] = kinds.get(u, 0) + 1
    check(f"{app}: left open for a minute: the line stays one", pa.lines == n0, f"requests {kinds}")
    check(f"{app}: nobody's picture is asked for again and again", not any("/api/avatar/" in u for u in kinds), "")
    ca.close(); cb.close()


def main():
    with session(browser=B, verify_theme=False) as s:
        for app in [a for a in sys.argv[1:] if a in HOOK] or list(HOOK): run(s, app)
    print(f"DONE {B}: failed {FAILS}", flush=True)
    sys.exit(1 if FAILS else 0)


main()
