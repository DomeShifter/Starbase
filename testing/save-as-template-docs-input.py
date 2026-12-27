#!/usr/bin/env python3
"""Card 629: templates inside Docs, with real clicks and keys.
Run:  starbase-browser-kit run JOB testing/save-as-template-docs-input.py     (SBK_BROWSER=firefox for the second browser)
save    : letters typed, then at once File > Save as template: they are in the template, the document stays open, no tab;
strip   : letters typed in an open template, then its button: they are in the new document, in My files, in a new tab;
offer   : File > New document has the card of my own template, and makes a document of it;
slow    : the save hangs, the window gives up, Cancel, the save lands: no template (a slow save alone does make one: `late`);
behind  : typed again while a save hangs, then at once the strip's button and Enter: the new tab is in front, and both words are in its document;
clash   : somebody else changed the template meanwhile: the new document is made of what was on this screen (now a conflicted copy);
failed  : the save is refused: no document, the empty tab is gone, the window says why;
viewer  : bob may only view the template: the strip says so, and he makes his own document of it;
pictures: light and dark, 1200 and 1440 px.
Names of cases after the script run only those."""
import html, io, json, os, re, sys, time, traceback, urllib.parse, zipfile
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"users": ["ada", "bob"]}
W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
P = "http://schemas.openxmlformats.org/package/2006"
M = "application/vnd.openxmlformats-officedocument.wordprocessingml"
HEAD = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
TEXT = "Dear neighbour, the allotment meets on Friday."
J = {"content-type": "application/json"}


def docx(kind="document"):
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("[Content_Types].xml", f'{HEAD}<Types xmlns="{P}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="{M}.{kind}.main+xml"/></Types>')
        z.writestr("_rels/.rels", f'{HEAD}<Relationships xmlns="{P}/relationships"><Relationship Id="r1" Type="{R}/officeDocument" Target="word/document.xml"/></Relationships>')
        z.writestr("word/document.xml", f'{HEAD}<w:document xmlns:w="{W}"><w:body><w:p><w:r><w:t>{TEXT}</w:t></w:r></w:p><w:sectPr/></w:body></w:document>')
    return out.getvalue()


def words(b):
    x = zipfile.ZipFile(io.BytesIO(b)).read("word/document.xml").decode()
    return html.unescape("".join(re.findall(r"<w:t(?: [^>]*)?>([^<]*)<", x)))


def files(s):
    r = s.ctx.request.get(s.base + "/api/files")
    assert r.status == 200, r.status
    return r.json()["files"]


def named(s, name):
    return [f for f in files(s) if f["name"] == name]


def text_of(s, fid):
    r = s.ctx.request.get(f"{s.base}/api/files/{fid}")
    assert r.status == 200, r.status
    return words(r.body())


def upload(s, name, folder, kind="document"):
    q = urllib.parse.urlencode({"name": name, "folder": folder, "as_is": 1})
    r = s.ctx.request.post(f"{s.base}/api/files?{q}", data=docx(kind))
    assert r.status == 201, r.status
    return r.json()["id"]


def until(fn, secs=25):
    end = time.time() + secs
    while time.time() < end:
        got = fn()
        if got: return got
        time.sleep(0.5)
    return None


def targets(s):
    return s.snapshot("targets") or {}


def wait_target(s, name):
    assert until(lambda: name in targets(s), 15), f"no {name} on the page"
    time.sleep(0.5)


def click_target(s, name):
    wait_target(s, name)
    s.click_text(name)


def pick_card(s, name):
    """Clicks a template's card; the wheel brings it in sight first, as with many templates it is further down."""
    card = f"new:card:{name}"
    wait_target(s, card)
    x, y = targets(s)["new:card:Blank"]
    for _ in range(40):
        end = targets(s)["new:create"][1] - 60
        if targets(s)[card][1] < end:
            break
        s.pg.mouse.move(x, y)
        s.pg.mouse.wheel(0, 120)
        time.sleep(0.4)
    assert targets(s)[card][1] < end, "the card comes in sight"
    s.click_text(card)


def doc(s, fid):
    s.open("docs", path=f"/docs/?file={fid}&test")
    assert until(lambda: TEXT in (s.snapshot("text") or ""), 60), "the document opens"
    time.sleep(1)


def type_at_start(s, what):
    p = s.snapshot("pages")[0]
    s.click_xy(p[0] + p[2] / 2, p[1] + p[3] / 2)
    s.key("ctrl+Home")
    s.pg.keyboard.type(what, delay=20)


def file_menu(s, row):
    s.click_text("menu:File"); time.sleep(0.6)
    s.click_text(row); time.sleep(0.8)


def fill(s, name):
    wait_target(s, "new:name")
    s.key("ctrl+a", settle=0.2)
    s.pg.keyboard.type(name, delay=20)


def main():
    br = os.environ.get("SBK_BROWSER") or "chromium"
    res = {}

    def case(name, fn):
        if sys.argv[1:] and name not in sys.argv[1:]: return
        try:
            fn(); res[name] = True
        except Exception as e:  # noqa: BLE001
            res[name] = False; print(f"  [{br}] {name}: line {[f.lineno for f in traceback.extract_tb(e.__traceback__) if f.filename == __file__][-1]}: {type(e).__name__}: {str(e)[:300]}", flush=True)
        print(f"  [{br}] {'ok  ' if res[name] else 'FAIL'} {name}", flush=True)

    with Session(theme="light") as s:
        with s.setup():
            s.sign_in("ada")
            folder = s.new_folder("Letters")
            stem, tstem = s.unique("Letter"), s.unique("Club letter")
            src = upload(s, stem + ".docx", folder)
            tpl = upload(s, tstem + ".dotx", folder, "template")

        def save():
            doc(s, src)
            url, pages = s.pg.url, len(s.ctx.pages)
            type_at_start(s, "TYPEDONE ")
            file_menu(s, "Save as template")
            wait_target(s, "new:title:Save as template")
            s.shot(f"{br}-save")
            name = s.unique("Made")
            fill(s, name); click_target(s, "new:create")
            got = until(lambda: named(s, name + ".dotx"))
            assert got and got[0]["folder"] == folder, f"beside the document: {got}"
            assert "TYPEDONE" in text_of(s, got[0]["id"]), "what was typed is in it"
            assert until(lambda: "message-bar" in targets(s), 10), "it is said"
            s.shot(f"{br}-saved")
            assert s.pg.url == url and len(s.ctx.pages) == pages, "the document stays, no tab"
        case("save", save)

        def strip():
            doc(s, tpl)
            type_at_start(s, "TYPEDTWO ")
            click_target(s, "template:from-it")
            wait_target(s, "new:title:New document")
            s.shot(f"{br}-from")
            name = s.unique("Invitation"); fill(s, name)
            with s.ctx.expect_page() as tab:
                click_target(s, "new:create")
            got = until(lambda: named(s, name + ".docx"))
            assert got and got[0]["folder"] == "ada", f"in My files: {got}"
            assert "TYPEDTWO" in text_of(s, got[0]["id"]), "what was typed is in it"
            assert until(lambda: got[0]["id"] in tab.value.url, 15), tab.value.url
            tab.value.close()
        case("strip", strip)

        def offer():
            mine = s.unique("Own template"); upload(s, mine + ".dotx", "ada", "template")
            doc(s, src)
            file_menu(s, "New document")
            s.shot(f"{br}-offer")
            pick_card(s, mine)
            s.shot(f"{br}-offer-chosen")
            name = s.unique("Offered")
            click_target(s, "new:name"); fill(s, name)
            with s.ctx.expect_page() as tab:
                click_target(s, "new:create")
            got = until(lambda: named(s, name + ".docx"))
            assert got and TEXT in text_of(s, got[0]["id"]), f"made of it: {got and text_of(s, got[0]['id'])!r}"
            tab.value.close()
        case("offer", offer)

        def held(name, wait, cancel):
            doc(s, src)
            seen, released = [], []
            def put(route):
                if route.request.method != "PUT": return route.fallback()
                if released: return route.fallback()
                seen.append(route)
            pat = re.compile(r"/api/files/")
            s.pg.route(pat, put)
            try:
                type_at_start(s, "SLOWLY ")
                file_menu(s, "Save as template")
                fill(s, name); click_target(s, "new:create")
                assert until(lambda: seen, 10), "the save is on its way"
                s.pg.wait_for_timeout(wait * 1000)
                s.shot(f"{br}-{'gave-up' if cancel else 'waiting'}")
                assert not named(s, name + ".dotx"), "nothing before the save"
                if cancel:
                    s.key("Escape")
                    assert "new:create" not in targets(s), "the window is closed"
            finally:
                released.append(True)
                for r in seen: r.continue_()
                s.pg.unroute(pat)

        def late():
            name = s.unique("Late"); held(name, 4, False)
            got = until(lambda: named(s, name + ".dotx"))
            assert got and "SLOWLY" in text_of(s, got[0]["id"]), "made once the save is there"
        case("late", late)

        def slow():
            name = s.unique("Slow"); held(name, 32, True)
            assert until(lambda: "SLOWLY SLOWLY" in text_of(s, src), 20), "the save landed"
            time.sleep(5)
            assert not named(s, name + ".dotx"), "a cancelled one is not made"
        case("slow", slow)

        # A browser that is driven by a script goes on calling a page behind another tab visible, and gives it a frame now
        # and then. So this case says so itself: from the new tab on, `document.hidden` is true and no frame comes.
        BEHIND = """(() => { const raf = window.requestAnimationFrame.bind(window), held = [];
            window.requestAnimationFrame = f => raf(t => window.__behind ? held.push(f) : f(t));
            Object.defineProperty(document, 'hidden', { get: () => !!window.__behind });
            const open = window.open.bind(window);
            window.open = (...a) => { const tab = open(...a); if (window.__armed) window.__behind = true; return tab };
            window.__heldFrames = () => held.length })()"""

        def behind():
            s.pg.add_init_script(BEHIND)
            name = s.unique("Behind")  # the window proposes the template's own name: no time to type another
            doc(s, upload(s, name + ".dotx", "ada", "template"))
            seen, released = [], []
            def put(route):
                if route.request.method != "PUT" or released: return route.fallback()
                seen.append(route)
            pat = re.compile(r"/api/files/")
            s.pg.route(pat, put)
            wait_target(s, "template:from-it")
            at, tab = targets(s)["template:from-it"], None
            try:
                type_at_start(s, "EARLIER ")
                for _ in range(40):
                    if seen: break
                    s.pg.wait_for_timeout(250)  # not time.sleep: the held request is only heard of in here
                assert seen, "INVALID: no first save on its way"
                t0 = time.time()
                s.pg.keyboard.type("SINCE ")
                s.pg.mouse.move(at[0], at[1]); s.pg.mouse.down(); s.pg.mouse.up()
                for _ in range(20):
                    if "new:create" in targets(s): break
                    s.pg.wait_for_timeout(50)
                else: raise AssertionError("INVALID: the window did not open")
                with s.ctx.expect_page() as opened:
                    s.pg.evaluate("window.__armed = true")
                    s.pg.keyboard.press("Enter")
                    took = time.time() - t0
                tab = opened.value; time.sleep(3)
                assert s.pg.evaluate("document.hidden"), "INVALID: the page still gets frames"
                assert not named(s, name + ".docx"), "nothing before the save"
            finally:
                released.append(True)
                for r in seen: r.continue_()
            try:
                got = until(lambda: named(s, name + ".docx"), 20)
                print(f"  [{br}] behind: {took:.1f} s from the letters to Enter, {s.pg.evaluate('window.__heldFrames()')} frames held", flush=True)
                assert took < 1.8, "INVALID: so slow that the document saved itself first"
                assert got, "made while the page is behind the new tab"
                text = text_of(s, got[0]["id"])
                assert "EARLIER" in text and "SINCE" in text, f"both words are in it: {text!r}"
                assert until(lambda: got[0]["id"] in tab.url, 15), tab.url
            finally:
                s.pg.unroute(pat); tab.close(); s.pg.bring_to_front()
        case("behind", behind)

        def clash():
            stem = s.unique("Clash")
            mine = upload(s, stem + ".dotx", "ada", "template")
            doc(s, mine)
            version = next(f for f in files(s) if f["id"] == mine)["version"]
            other = docx("template")
            r = s.ctx.request.put(f"{s.base}/api/files/{mine}", data=other, headers={"If-Match": version})
            assert r.status == 200, f"INVALID: the other change: {r.status} {r.text()[:200]}"
            click_target(s, "template:from-it")
            wait_target(s, "new:name")
            s.key("Escape")
            type_at_start(s, "ONSCREEN ")
            at = targets(s)["template:from-it"]
            s.pg.mouse.move(at[0], at[1], steps=3); s.pg.wait_for_timeout(100)
            s.pg.mouse.down(); s.pg.wait_for_timeout(60); s.pg.mouse.up()
            copies = lambda: [f for f in files(s) if "conflicted copy" in f["name"] and stem in f["name"]]
            wait_target(s, "new:name")
            assert until(copies, 15), "INVALID: no conflicted copy while the window is open"
            name = s.unique("From clash"); fill(s, name)
            with s.ctx.expect_page() as tab:
                click_target(s, "new:create")
            got = until(lambda: named(s, name + ".docx"))
            assert got and "ONSCREEN" in text_of(s, got[0]["id"]), "made of what was on the screen"
            tab.value.close()
        case("clash", clash)

        def failed():
            doc(s, tpl)
            pat = re.compile(r"/api/files/")
            s.pg.route(pat, lambda r: r.fulfill(status=500, body='{"error":"no"}', content_type="application/json") if r.request.method == "PUT" else r.fallback())
            try:
                type_at_start(s, "REFUSED ")
                click_target(s, "template:from-it")
                name = s.unique("Refused"); fill(s, name)
                pages = len(s.ctx.pages)
                click_target(s, "new:create")
                time.sleep(6)
                s.shot(f"{br}-failed")
                assert len(s.ctx.pages) == pages, "the empty tab is gone"
                assert "new:create" in targets(s), "the window is still there, with why"
                assert not named(s, name + ".docx"), "no document"
            finally:
                s.pg.unroute(pat)
        case("failed", failed)

        r = s.ctx.request.post(f"{s.base}/api/files/{tpl}/sharing", data=json.dumps({"people": {"bob": "view"}}), headers=J)
        assert r.status == 200, r.status

    def viewer():
        with Session(theme="light") as s:
            s.sign_in("bob"); doc(s, tpl)
            click_target(s, "template:from-it")
            name = s.unique("Bobs"); fill(s, name)
            s.shot(f"{br}-viewer")
            with s.ctx.expect_page():
                click_target(s, "new:create")
            got = until(lambda: named(s, name + ".docx"))
            assert got and got[0]["folder"] == "bob", got
    case("viewer", viewer)

    def pictures():
        for look in ("light", "dark"):
            for width in (1200, 1440):
                with Session(theme=look) as s:
                    s.sign_in("ada"); s.pg.set_viewport_size({"width": width, "height": 800}); doc(s, tpl)
                    assert "template:from-it" in targets(s), "the strip"
                    s.shot(f"{br}-strip-{width}-{look}")
                    file_menu(s, "Save as template"); wait_target(s, "new:title:Save as template")
                    s.shot(f"{br}-window-{width}-{look}")
                    s.key("Escape"); file_menu(s, "New document"); time.sleep(2)
                    s.shot(f"{br}-new-{width}-{look}")
    case("pictures", pictures)
    print(f"{'PASS' if all(res.values()) else 'FAIL'} save-as-template-docs {br} {res}", flush=True)
    sys.exit(0 if all(res.values()) else 1)


main()
