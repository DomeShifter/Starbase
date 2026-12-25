"""Card 578 in a real browser, on plain http: an arrow over the controls of every app, and words that are meant to
be copied (backup codes, a file's details, people's names, what went wrong, a card somebody may only look at) are
marked with the mouse, copied with Ctrl+C and read back by pasting them into a box. Ctrl+X on a comment's words in
Slides copies them and leaves the chosen shape where it is. In Sheets a link's address copied from its card brings no
formatted copy of the cell behind it.
  starbase-browser-kit run JOB testing/card578-pointer-everywhere-input.py     (SBK_BROWSER=firefox for the other browser)
  --only codes,details,people,share,error,viewer,board,slides,sheets,apps   runs only those parts
Exit 3 = INVALID: the script could not look, which is neither a pass nor a fault in the product."""
import base64, hashlib, hmac, json, os, re, socket, struct, sys, time
from starbase_browser import session, _login
BR = os.environ.get("SBK_BROWSER") or "chromium"
ONLY = sys.argv[sys.argv.index("--only") + 1].split(",") if "--only" in sys.argv else []
J = {"Content-Type": "application/json"}
HOOKS = "['starsheets','stardocs','starslides'].find(h=>window[h])"
CUR = "(()=>{const c=[...document.querySelectorAll('canvas')].pop();return c?getComputedStyle(c).cursor:'?'})()"
FRAMES = "new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>requestAnimationFrame(r))))"
# Fields to type in keep the text cursor; the check must also SEE one, or it is blind.
FIELD = re.compile(r"^notes:new(-text)?$|search|field|name.box|formula|cell|caption|capture|zoom|font size|editor|input|title|toolbar:size", re.I)
PLACES = [("drive", "/?app=drive&test"), ("photos", "/?app=photos&test"), ("notes", "/?app=notes&test"), ("kanban", "/?app=kanban&test"),
          ("sheets", "/?file={sheet}&test"), ("docs", "/docs/?file={doc}&test"), ("slides", "/slides/?file={slides}&test")]
SAMENAME = "Pat Pointer"
FAULT = "The server said 400"
bad, STAMP = [], str(int(time.time()))


def invalid(why):
    print("INVALID", why, flush=True); sys.exit(3)


def want(name, ok, got=""):
    print(("PASS " if ok else "FAIL ") + f"[{BR}] " + name, "" if ok else str(got)[:400], flush=True)
    if not ok: bad.append(name)


class P:
    """One page: the test hook, the mouse, the pointer's shape and the clipboard."""
    def __init__(s, sess, page): s.s, s.pg = sess, page
    def zz(s, t): s.pg.wait_for_timeout(int(t * 1000))
    def state(s):
        h = s.pg.evaluate(HOOKS); return json.loads(s.pg.evaluate(f"{h}.wait({h}.state())")).get("ok") or {}
    def targets(s): return s.state().get("targets") or {}
    def shot(s, n): s.pg.screenshot(path=f"{s.s.shots}/{n}-{BR}.png")
    def open(s, path):
        s.s.goto(path, page=s.pg); last = -1
        for _ in range(30):
            n = len(s.targets())
            if n and n == last: return
            last = n; s.zz(1)
    def find(s, *names, secs=8):
        """The first of these targets that is there ("x:*" = one that begins so)."""
        end = time.time() + secs
        while True:
            t = s.targets()
            for n in names:
                k = n if n in t else next((k for k in sorted(t) if n.endswith("*") and k.startswith(n[:-1])), None)
                if k: return k, t[k][:2]
            if time.time() > end: s.shot("missing"); invalid(f"none of {names} on the screen: {sorted(t)[:70]}")
            s.zz(.4)
    def click(s, *names, **kw):
        k, at = s.find(*names); s.pg.mouse.move(*at); s.zz(.25); s.pg.mouse.click(*at, **kw); s.zz(.9); return k
    def quick(s, x, y): s.pg.mouse.move(x, y); s.pg.evaluate(FRAMES); return s.pg.evaluate(CUR)
    def cur(s, x, y):
        a = s.quick(x, y)
        for _ in range(6):
            s.zz(.03); b = s.pg.evaluate(CUR)
            if a == b: return b
            a = b
        return a
    def probe(s, name):
        """Rests the mouse on everything the hook names: (how many, what has a wrong shape, how many text cursors)."""
        w, h = s.pg.evaluate("[innerWidth,innerHeight]"); n = texts = 0; wrong = []
        for k, v in sorted(s.targets().items()):
            x, y = v[:2]
            if not (0 <= x < w and 0 <= y < h): continue
            c = s.cur(x, y); n += 1; texts += c == "text"
            if c == "pointer" or (c == "text" and not FIELD.search(k)): wrong.append((k, c))
        s.shot(name); return n, wrong, texts
    def mark(s, at, to=None):
        if to: s.pg.mouse.move(*at); s.pg.mouse.down(); s.pg.mouse.move(*to, steps=8); s.zz(.2); s.pg.mouse.up()
        else: s.pg.mouse.click(*at, click_count=3)
        s.zz(.4)
    def run(s, id, **params):
        """Runs a command of the open app through the test hook."""
        h = s.pg.evaluate(HOOKS); r = json.loads(s.pg.evaluate(f"([id, p]) => {h}.wait({h}.run(id, p))", [id, params]))
        if "err" in r: invalid(f"{id}: {r['err']}")
        s.zz(.5); return r["ok"]
    def copied(s, at, marker, key="c", to=None):
        """Marks the line of words at `at` (a triple click, or a drag to `to`), presses Ctrl+C (or `key`) and reads the clipboard by pasting it into a
        plain box in a tab of its own (`html`: the formatted copy that came with it). No `at`: nothing is marked. The box puts `marker` there first: an old copy can't pass for a new one."""
        box = getattr(s, "box", None)
        if box is None:
            box = s.box = s.pg.context.new_page(); box.set_content("<textarea id=t></textarea><script>addEventListener('paste', e => { window.html = e.clipboardData.getData('text/html') })</script>")
        def put(v): box.bring_to_front(); box.click("#t"); box.fill("#t", v)
        put(marker); box.keyboard.press("Control+a"); box.keyboard.press("Control+c")
        put(""); box.keyboard.press("Control+v"); seen = box.input_value("#t")
        if seen != marker: invalid(f"the clipboard can't be read in this browser: {seen!r}")
        s.pg.bring_to_front(); s.zz(.2)
        if at: s.mark(at, to)
        s.pg.keyboard.press("Control+" + key); s.zz(.5)
        put(""); box.keyboard.press("Control+v"); got = box.input_value("#t"); s.html = box.evaluate("window.html"); s.pg.bring_to_front(); s.zz(.2)
        return "" if got == marker else got
    def words(s, box, fits, what, step=(26, 8)):
        """Looks in `box` for words with a text cursor and copies each until one `fits`; every copied text.
        Gives up when ten places in a row copy nothing."""
        x0, y0, x1, y1 = box; got = []; spots = 0; y = y0
        while y < y1:
            x, last = x0, None
            while x < x1:
                c = s.quick(x, y)
                if c != "text": last = None
                elif last is None or x - last >= 78:  # a name and the username behind it stand close together
                    last = x; spots += 1; t = s.copied((x + 3, y), f"marker-{STAMP}-{spots}").strip()
                    if t and t not in got: got.append(t)
                    if spots >= 10 and not got: print("    ten places with a text cursor, nothing copied:", what, flush=True); return got
                    if any(fits(g) for g in got): return got
                x += step[0]
            y += step[1]
        s.shot("words-" + re.sub(r"\W+", "-", what)); return got


def plain_http(s):
    """The same server by this machine's own address: a browser takes localhost for a secure page, and there copying
    goes another way than on the plain http people use."""
    k = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); k.connect(("192.0.2.1", 9)); own = k.getsockname()[0]; k.close()
    s.base = f"http://{own}:{s.base.rsplit(':', 1)[1]}"; _login(s.ctx, s.base, s.user, s.password); s.goto("/?app=drive&test")
    if s.page.evaluate("window.isSecureContext"): invalid("this must run on plain http")


def middle(p, half, top=90, bottom=60):
    """The part of the window where a dialog stands, `half` of its width to each side."""
    w, h = p.pg.evaluate("[innerWidth,innerHeight]"); return (w / 2 - half, top, w / 2 + half, h - bottom)


def totp(secret):
    if 30 - time.time() % 30 < 4: time.sleep(4.5)
    k = base64.b32decode(secret.replace(" ", "").upper() + "=" * (-len(secret.replace(" ", "")) % 8))
    h = hmac.new(k, struct.pack(">Q", int(time.time() // 30)), hashlib.sha1).digest(); o = h[19] & 15
    return "%06d" % ((struct.unpack(">I", h[o:o + 4])[0] & 0x7fffffff) % 1000000)


def codes(s, p):
    """The two-step secret and the backup codes, which are shown only once and have no Copy button. A file is selected
    behind the window: Ctrl+C is for the marked words (card "Drive: Ctrl+C copies the files behind a window")."""
    cap = {}; m, k = s.page.mouse, s.page.keyboard
    def resp(r):
        if r.url.endswith("/api/me/2fa/start") and r.ok: cap["secret"] = r.json()["secret"]
        if r.url.endswith("/api/me/2fa/on") and r.ok: cap["codes"] = r.json()["backup_codes"]
    s.page.on("response", resp); p.open("/?app=drive&test"); p.click(f"item:c578-doc-{BR}*")
    for t in ("account:avatar", "Sign-in and security\u2026", "2fa:turn-on"): p.click(t)
    p.zz(1.5); x, y = p.find("2fa:code")[1]
    want("the authenticator secret: text cursor", "text" in [p.cur(x - 60, y - d) for d in range(24, 90, 4)])
    def down(): m.move(640, 450); m.wheel(0, 1500); p.zz(1)
    down(); p.click("2fa:code"); k.type(totp(cap["secret"])); p.zz(.4); p.click("2fa:confirm"); p.zz(2); down(); p.shot("codes")
    if "codes" not in cap: invalid("two-step was not turned on, see the picture codes")
    x, y = p.find("2fa:done")[1]; row = None
    for d in range(24, 90, 3):
        for q in range(-40, 1, 20):
            if row is None and p.cur(x + q, y - d) == "text": row = (x + q, y - d)
    want("a backup code: text cursor", row is not None)
    got = p.copied(row, f"marker-{STAMP}-code") if row else ""
    off = s.page.evaluate("c => fetch('/api/me/2fa/off', {method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify({code: c})}).then(r => r.status)", cap["codes"][-1])
    if off != 200: invalid(f"two-step could not be turned off again: {off}")
    want("a whole backup code is really copied", got.strip() in cap["codes"], repr(got[:12]))


def details(s, p):
    """A file's details, beside the list in which that file is selected."""
    p.open("/?app=drive&test"); item = p.click(f"item:c578-doc-{BR}*", button="right"); p.click("Details", "menu:details", "Details\u2026"); p.zz(1.2)
    w = p.pg.evaluate("innerWidth"); got = p.words((w - 230, 120, w - 40, 420), bool, "details")
    want("a file's details are really copied", any(got), got)
    # The other way: nothing marked, the same file selected: Ctrl+C and Ctrl+V copy the FILE, as always.
    before = {f["id"] for f in s.ctx.request.get(f"{s.base}/api/files").json()["files"]}
    p.open("/?app=drive&test"); p.click(item); s.page.keyboard.press("Control+c"); p.zz(.8); s.page.keyboard.press("Control+v"); new = set()
    for _ in range(20):
        new = {f["id"] for f in s.ctx.request.get(f"{s.base}/api/files").json()["files"]} - before
        if new: break
        p.zz(.5)
    want("with no words marked Ctrl+C and Ctrl+V still copy the file", len(new) == 1, new)
    # In a text box Ctrl+C is the box's.
    find = lambda: str((p.state().get("home") or {}).get("search")); k = s.page.keyboard
    p.click(item); p.click("drive:search"); k.type("zebra"); p.zz(.6)
    if find() != "zebra": invalid(f"the search box did not take typing: {find()!r}")
    k.press("Control+a"); k.press("Control+c"); p.zz(.4); k.press("End"); k.press("Control+v"); p.zz(.8)
    want("in a text box Ctrl+C copies its text", find() == "zebrazebra", find())


def people(s, two):
    """Settings > People, as the owner: a person's name and the name they sign in with."""
    c = s.owner_ctx(); p = P(s, c.new_page()); p.pg.set_viewport_size({"width": 1300, "height": 900}); p.open("/?app=drive&test")
    p.click("account:avatar"); p.click("People\u2026"); p.zz(1.5); p.shot("people")
    got = []
    def fits(g): return any(u in g for u in two)
    m = p.pg.mouse
    for _ in range(4):  # the list may be longer than the window
        got += p.words(middle(p, 215, 120, 280), fits, "people")
        if any(map(fits, got)): break
        m.move(650, 450); m.wheel(0, 300); p.zz(.8)
    want("Settings > People: the name to sign in with is really copied", any(map(fits, got)), got)
    want("Settings > People: a person's name is really copied", any(SAMENAME in g for g in got), got); c.close()


def share_window(p):
    p.click(f"item:c578-doc-{BR}*", button="right"); p.click("Share\u2026"); p.zz(2)


def share(s, p, two):
    """A share window over the selected file: two people with one name, so their usernames show beside it."""
    p.open("/?app=drive&test"); share_window(p); p.shot("share")
    got = p.words(middle(p, 260, 200, 400), lambda g: any(u in g for u in two), "share")
    want("a share window: a person's name is really copied", any(SAMENAME in g for g in got), got)
    want("a share window: the username is really copied", any(u in g for g in got for u in two), got)


def error(s, p):
    """What went wrong, in a window over the selected file."""
    p.open("/?app=drive&test"); at = "**/api/files/*/sharing*"
    s.page.route(at, lambda r: r.fulfill(status=400, content_type="text/plain", body="no")); share_window(p); p.zz(2); p.shot("error")
    got = p.words(middle(p, 260, 95, 700), lambda g: FAULT in g, "error"); s.page.unroute(at)
    want("an error message is really copied", any(FAULT in g for g in got), got)


def board(s, p, id):
    """An open board with a card on it: its column names, card and buttons all show the arrow, between the controls too."""
    p.open(f"/?board={id}&test"); k = s.page.keyboard; p.click("kanban:add*", "kanban:new-card*"); p.click("kanban:card-title")
    k.press("Control+a"); k.type("Paint the shed"); p.zz(.6); p.click("kanban:card-done"); p.zz(1.5)
    x, y = p.find("kanban:card:0:*")[1]; c = [p.cur(x + d, y) for d in (-120, -60, 0, 60)]
    want("a Kanban card and its title: arrow", set(c) <= {"default", "grab"}, c)
    n, wrong, _ = p.probe("board"); want(f"open board: {n} controls show the arrow", n >= 5 and not wrong, wrong)
    w, h = p.pg.evaluate("[innerWidth,innerHeight]"); odd = {}; pts = 0
    for y in range(110, h - 10, 14):
        for x in range(12, w - 10, 26):
            c = p.quick(x, y); pts += 1
            if c not in ("default", "grab"): odd.setdefault(c, []).append((x, y))
    want(f"open board: arrow at {pts} points under the top bar", not odd, {c: (len(v), v[:6]) for c, v in odd.items()})


def slides(p, id):
    """A shape chosen on the slide and a comment's words marked beside it: Ctrl+X copies the words and the shape stays.
    With nothing marked, before and after, it cuts the shape."""
    words = "Is this the newest picture?"; k = p.pg.keyboard
    p.open(f"/slides/?file={id}&test"); p.run("comment.add", text=words); p.run("view.pane", pane="comments"); p.zz(1)
    w, h = p.pg.evaluate("[innerWidth,innerHeight]"); shapes = lambda: p.state().get("shapeCount")
    x = w - 200; line = next((y for y in range(110, h - 60, 4) if p.cur(x, y) == "text"), None)
    p.shot("slides")
    if line is None: invalid("the comment's words are not in the pane, see the picture slides")
    line += 5; left = x
    while p.quick(left - 6, line) == "text": left -= 6
    def chosen(why):
        """Puts a new shape on the slide, which is then the chosen one: how many there are."""
        p.run("insert.textBox", rect=[60, 380, 400, 60], text="Precious"); n = shapes()
        sel = p.run("document.inspect")["selection"]
        if not sel.get("shapes"): invalid(f"{why}: no shape is chosen: {sel}")
        return n
    p.pg.mouse.click(x, h - 120); p.zz(.4)  # the empty part of the pane: the page has the keys
    n = chosen("nothing marked"); k.press("Control+x"); p.zz(.8); want("Slides, nothing marked: Ctrl+X cuts the shape", shapes() == n - 1, (n, shapes()))
    n = chosen("words marked"); got = p.copied((left + 1, line), f"marker-{STAMP}-cut", key="x", to=(w - 20, line)); p.shot("slides-marked")
    sel = p.run("document.inspect")["selection"]
    if not sel.get("shapes") and shapes() == n: invalid(f"marking the words let the shape go: {sel}")
    want("Slides, a comment's words marked: Ctrl+X leaves the shape", shapes() == n, (n, shapes()))
    want("Slides, a comment's words marked: the clipboard holds them", got.strip() == words, repr(got))
    p.run("view.pane", pane="comments", toggle=True); k.press("Control+x"); p.zz(.8)
    want("Slides, the comments closed with their words marked: Ctrl+X cuts the shape", shapes() == n - 1, (n, shapes()))


def sheets(p, id):
    """A cell with a link is chosen and its card shows the address. The cell's own copy has a formatted form too; marked
    words must not leave that beside them, or an e-mail, a document or a sheet pastes the cell instead of the words."""
    url = "https://example.com/pointer"; p.open(f"/?file={id}&test")
    p.run("cell.set", cell="A1", input=f'=HYPERLINK("{url}","Price list")'); p.run("selection.set", cell="B2"); p.run("selection.set", cell="A1"); p.zz(1)
    if (p.state().get("linkCard") or {}).get("url") != url: p.shot("sheets"); invalid(f"no card for the link: {p.state().get('linkCard')}")
    got = p.copied(None, f"marker-{STAMP}-cell")
    if got.strip() != "Price list" or "Price list" not in p.html: invalid(f"the cell itself was not copied with its formatting: {got!r} {p.html[:200]!r}")
    at = next(((x, y) for y in range(150, 420, 4) for x in (100, 140, 180) if p.cur(x, y) == "text"), None); p.shot("sheets")
    if not at: invalid("the address is not on the card, see the picture sheets")
    got = p.copied((at[0], at[1] + 4), f"marker-{STAMP}-url")
    want("Sheets, a link's address marked on its card: really copied", got.strip() == url, repr(got))
    want("Sheets, a link's address marked on its card: no copy of the cell comes with it", "Price list" not in p.html, repr(p.html[:200]))


def viewer(s, id, who, password):
    """A Kanban card somebody may only look at: its title."""
    r = s.ctx.request.post(f"{s.base}/api/files/{id}/sharing", headers=J, data=json.dumps({"people": {who: "view"}}))
    if not r.ok: invalid(f"the board could not be shared: {r.status} {r.text()[:200]}")
    c = s.browser.new_context(color_scheme=s.scheme, viewport={"width": 1300, "height": 900}); _login(c, s.base, who, password)
    p = P(s, c.new_page()); p.open(f"/?board={id}&test"); p.click("kanban:expand:0:0"); p.zz(1); p.find("kanban:view-only"); p.shot("viewer")
    x, y = p.find("kanban:card-title")[1]; want("a card as a viewer: text cursor over its title", p.cur(x, y) == "text", p.cur(x, y))
    got = p.copied((x, y), f"marker-{STAMP}-card"); want("a card as a viewer: its title is really copied", got.strip() == "Paint the shed", repr(got)); c.close()


with session(headless=True) as s:
    part = lambda n: not ONLY or n in ONLY
    p, rq, made = P(s, s.page), s.ctx.request, {}
    plain_http(s)
    own = s.owner_ctx(); two = [f"c578a{STAMP}{BR[0]}", f"c578b{STAMP}{BR[0]}"]; password = "made-up-" + STAMP
    try:
        for u in two:
            r = own.request.post(f"{s.base}/api/users", headers=J, data=json.dumps({"username": u, "name": SAMENAME, "password": password}))
            if not r.ok: invalid(f"no account made: {r.status} {r.text()[:200]}")
        for kind in ("sheet", "doc", "slides", "board"):
            r = rq.post(f"{s.base}/api/new?kind={kind}&name=c578-{kind}-{BR}-{STAMP}&folder=&token=p{time.time_ns()}")
            if not r.ok: invalid(f"no {kind} made: {r.status} {r.text()[:200]}")
            made[kind] = r.json()["id"]
        r = rq.post(f"{s.base}/api/files/{made['doc']}/sharing", headers=J, data=json.dumps({"people": {u: "view" for u in two}}))
        if not r.ok: invalid(f"the file could not be shared: {r.status} {r.text()[:200]}")
        if part("apps"):
            seen = 0
            for place, path in PLACES:
                p.open(re.sub(r"\{(\w+)\}", lambda m: made[m[1]], path)); n, wrong, texts = p.probe(place); seen += texts
                if n < 5: invalid(f"{place}: only {n} controls")
                want(f"{place}: {n} controls show the arrow", not wrong, wrong)
            if not seen: invalid("no text cursor seen over any field")
        if part("board") or part("viewer"): board(s, p, made["board"])
        if part("viewer"): viewer(s, made["board"], two[0], password)
        if part("details"): details(s, p)
        if part("slides"): slides(p, made["slides"])
        if part("sheets"): sheets(p, made["sheet"])
        if part("share"): share(s, p, two)
        if part("error"): error(s, p)
        if part("people"): people(s, two)
        if part("codes"): codes(s, p)
    finally:
        for u in two: own.request.delete(f"{s.base}/api/users?username={u}")
print("FAIL card578" if bad else "PASS card578", bad)
raise SystemExit(1 if bad else 0)
