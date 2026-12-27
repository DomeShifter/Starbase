#!/usr/bin/env python3
"""Card 627, real mouse and keys: Settings > Docs > Editing > Correct while I type, and Undo right after a correction.
Own accounts of the test server. Exit 1: the product fails; exit 3 / INVALID: the test's own set-up failed."""
import html, io, json, os, re, sys, time, zipfile
import starbase_ui

FAILS = []
B = "firefox" if os.environ.get("SBK_BROWSER") == "firefox" else "chromium"
TYPED = '"hi" teh -- 1/2 (c) end'
CORRECTED = "“hi” the – ½ © end"  # A word in quotes gets no capital, as ever.


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok: FAILS.append(what)


def with_link(shown, target):
    """A Word file with one line: "See " and a link that says `shown` and goes to `target`."""
    w, office = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"', "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
    package, types = "http://schemas.openxmlformats.org/package/2006", "application/vnd.openxmlformats"
    parts = {
        "[Content_Types].xml": f'<Types xmlns="{package}/content-types"><Default Extension="rels" ContentType="{types}-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="{types}-officedocument.wordprocessingml.document.main+xml"/></Types>',
        "_rels/.rels": f'<Relationships xmlns="{package}/relationships"><Relationship Id="rId1" Type="{office}/officeDocument" Target="word/document.xml"/></Relationships>',
        "word/_rels/document.xml.rels": f'<Relationships xmlns="{package}/relationships"><Relationship Id="rId1" Type="{office}/hyperlink" Target="{target}" TargetMode="External"/></Relationships>',
        "word/document.xml": f'<w:document {w} xmlns:r="{office}"><w:body><w:p><w:r><w:t xml:space="preserve">See </w:t></w:r><w:hyperlink r:id="rId1"><w:r><w:t>{shown}</w:t></w:r></w:hyperlink></w:p></w:body></w:document>',
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w") as z:
        for name, xml in parts.items(): z.writestr(name, '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' + xml)
    return out.getvalue()


def links_in(data):
    """Each link of a Word file: what it says and where it goes."""
    z = zipfile.ZipFile(io.BytesIO(data)); goes = {}
    for one in re.findall(r"<Relationship [^>]*>", z.read("word/_rels/document.xml.rels").decode()):
        goes[re.search(r'\bId="([^"]*)"', one)[1]] = html.unescape(re.search(r'\bTarget="([^"]*)"', one)[1])
    found = re.findall(r'<w:hyperlink [^>]*r:id="([^"]+)"[^>]*>(.*?)</w:hyperlink>', z.read("word/document.xml").decode(), re.S)
    return [(html.unescape("".join(re.findall(r"<w:t(?: [^>]*)?>([^<]*)<", body))), goes[i]) for i, body in found]


def setup(ok, what, d=""):
    if not ok: print("INVALID: setup: " + what, str(d)[:300], flush=True); sys.exit(3)


with starbase_ui.Session(B, base=os.environ["SBK_BASE"], theme="dark" if "dark" in sys.argv[1:] else "light", outdir=os.environ.get("SBK_SHOTS", "shots")) as u:
    first = u.ctx
    text = lambda: (u.snapshot("text") or "")
    has = lambda t: t in (u.snapshot("targets") or {})
    NAMES = "on quotes sentences words dashes fractions links lists two_capitals caps_lock days raised lines emphasis full_stop".split()

    def account():
        """The choices on the account, each under a name of its own."""
        kept = u.ctx.request.get(u.base + "/api/info").json()["settings"]
        return {n[len("corrections."):]: e["v"] for n, e in kept.items() if n.startswith("corrections.") and e["v"] is not None}

    # Longer than the wait before a choice is sent, and the answer.
    kept = lambda name, want: u.wait_for(lambda: account().get(name) == want, 15)

    def docs(path=None):
        u.open("docs", path=path) if path else u.open("docs")
        setup(u.wait_for(lambda: u.snapshot("pages"), 30), "a document opens"); time.sleep(2)

    def here(): return "/" + u.pg.url.split("/", 3)[3]
    def typ(keys): u.pg.keyboard.type(keys, delay=70); time.sleep(.4)

    def line(keys):
        """A new line at the end with `keys`; gives what stands there."""
        u.pg.keyboard.press("Control+End"); time.sleep(.2); u.pg.keyboard.press("Enter"); time.sleep(.3); typ(keys)
        return text().rstrip("\n").split("\n")[-1]

    def settings():
        u.click_text("menu:Tools"); time.sleep(.6); u.click_text("AutoCorrect…"); time.sleep(1.5)

    def click(part): u.click_text("settings:corrections-" + part); time.sleep(.6)
    def close(): u.click_text("settings:close"); time.sleep(1)

    def another_browser(state):
        """A browser of its own, signed in as the same person."""
        u.ctx = u.b.new_context(viewport={"width": 1280, "height": 800}, storage_state={"cookies": state["cookies"], "origins": []})
        u.pg = u.ctx.new_page(); starbase_ui.set_theme(u.ctx, u.theme == "dark"); docs(); u.click_xy(640, 420)

    u.sign_in("ada"); docs(); u.click_xy(640, 420); time.sleep(.5)

    def set_all(to):
        """The account's choices are `to` and nothing else."""
        changes = {"corrections." + n: {"v": to.get(n)} for n in NAMES}
        r = u.ctx.request.post(u.base + "/api/me/settings", data=json.dumps({"for": u.user, "changes": changes}), headers={"content-type": "application/json"})
        setup(r.status == 200 and account() == to, "the account's choices are set", r.status)

    # As at first: another browser's run may have used this account. (A version without these names refuses them.)
    u.ctx.request.post(u.base + "/api/me/settings", data=json.dumps({"for": u.user, "changes": {"corrections." + n: {"v": None} for n in NAMES}}), headers={"content-type": "application/json"})
    docs(here()); u.click_xy(640, 420); time.sleep(.5)

    # What was typed comes back with one Undo.
    typ("First"); got = line('Say "'); setup(got == "Say “", "a quote is curled", got)
    u.pg.keyboard.press("Control+z"); time.sleep(.5)
    got = text().rstrip("\n").split("\n")[-1]; check(got == 'Say "', "Ctrl+Z right after a quote gives back the straight one", got)
    line("take teh"); u.pg.keyboard.press("Enter"); time.sleep(.5)
    got = text().split("\n"); setup("Take the" in got or "take the" in got, "Enter corrects the word", got)
    lines = len(got); u.pg.keyboard.press("Control+z"); time.sleep(.5); got = text().split("\n")
    check(any(l.endswith("ake teh") for l in got) and len(got) == lines, "Ctrl+Z after Enter gives back the word, the new line stays", got)

    # What stays as it was typed.
    got = line("My MSc and BSc. THe end ").rstrip(); check(got == "My MSc and BSc. The end", "degrees keep their two capitals", got)
    got = line("We sat there. he ").rstrip(); setup(got == "We sat there. He", "a sentence gets its capital", got)
    for _ in range(3): u.pg.keyboard.press("Backspace"); time.sleep(.1)
    typ("he left "); got = text().rstrip().split("\n")[-1]
    check(got == "We sat there. he left", "a word made small again with Backspace stays small", got)
    got = line("Red a--b ").rstrip(); setup(got == "Red a—b", "two hyphens become a dash", got)
    u.pg.keyboard.press("Control+z"); time.sleep(.5); typ("c d "); got = text().rstrip().split("\n")[-1]
    check(got == "Red a--b c d", "after Undo the two hyphens further back stay", got)

    settings(); u.shot("settings")
    if not has("settings:corrections-on"):
        check(False, "Tools > AutoCorrect opens Settings at Correct while I type", sorted(u.snapshot("targets") or {})[:20]); sys.exit(1)
    check(True, "Tools > AutoCorrect opens Settings at Correct while I type")
    was = text(); typ("abc"); check(text() == was, "nothing typed in Settings reaches the page")
    set_all({}); docs(here()); u.click_xy(640, 420)  # As at first: the other browser's run used this account too.

    got = line(TYPED); check(got == CORRECTED, "at first everything is corrected", got)
    settings(); click("more"); u.pg.mouse.wheel(0, 900); time.sleep(.8); u.shot("settings-more")
    setup(has("settings:corrections-full_stop"), "More corrections is open"); u.pg.mouse.wheel(0, -2000); time.sleep(.5); close()
    settings(); click("on"); u.shot("settings-off"); close(); setup(kept("on", False), "kept", account())
    was = text().rstrip("\n"); got = line(TYPED); check(got == TYPED, "switched off: as typed", got)
    check(text().startswith(was), "what was there is not changed", text())
    docs(here()); u.click_xy(640, 420); got = line(TYPED); check(got == TYPED, "off after a reload", got)

    # A second browser of the same person; there it is switched on again, without quotes.
    who = u.ctx.storage_state(); another_browser(who)
    got = line(TYPED); check(got == TYPED, "off in another browser of the same person", got)
    settings(); click("on"); click("quotes"); close(); setup(kept("quotes", False) and kept("on", True), "kept", account())
    got = line(TYPED); check(got == CORRECTED.replace("“hi”", '"hi"'), "on again, without curly quotes", got)
    u.ctx.close(); u.ctx = first; u.pg = first.pages[0]; docs(here()); u.click_xy(640, 420)
    got = line(TYPED); check(got == CORRECTED.replace("“hi”", '"hi"'), "the first browser follows", got)

    # Until the account answers, a click counts; what was chosen elsewhere stays.
    held = []
    u.pg.route("**/api/info*", lambda r: held.append(r)); docs(here()); setup(held, "the account's answer is held back")
    settings(); click("dashes"); close(); u.click_xy(640, 420)
    got = line("Red -- blue c"); check(got == "Red -- blue c", "used before the account answers", got)
    u.pg.unroute("**/api/info*")
    for r in held:
        try: r.continue_()
        except Exception as e: print("already let go:", str(e)[:80], flush=True)
    check(kept("dashes", False) and account().get("quotes") is False, "the click reaches the account and the other choice stays", account())

    # Two tabs that are both open already: each changes another tick, and neither brings the other one back.
    set_all({}); docs(here()); one = u.pg; path = here(); two = u.ctx.new_page(); u.pg = two; docs(path); u.click_xy(640, 420)
    u.pg = one; one.bring_to_front(); settings(); click("fractions"); close(); setup(kept("fractions", False), "the first tab's tick is kept", account())
    u.pg = two; two.route("**/api/info*", lambda r: r.abort())  # It doesn't hear of the first one's choice.
    two.bring_to_front(); settings(); click("words"); close(); setup(kept("words", False), "the second tab's tick is kept", account())
    check(account() == {"fractions": False, "words": False}, "two tabs: both ticks stay", account())
    two.close(); u.pg = one; one.bring_to_front()

    # The account's settings can't be read, and a save fails: the choice counts, the row says that it waits,
    # and no tick moves when the row says so by itself.
    def unread(r):
        answer = r.fetch(); body = answer.json(); body["settings"] = None; r.fulfill(response=answer, json=body)
    place = lambda: u.snapshot("targets")["settings:corrections-quotes"]
    waits = lambda: has("settings:corrections-waits")
    set_all({}); docs(here())  # Read once: while the account can't be read, the page goes by what it knew last.
    u.pg.route("**/api/info*", unread); u.pg.route("**/api/me/settings", lambda r: r.fulfill(status=503, json={"error": "damaged"}))
    docs(here()); u.click_xy(640, 420); settings(); at = place(); check(not waits(), "nothing is said while nothing waits")
    click("quotes"); time.sleep(1.5); u.shot("settings-unread"); check(waits(), "a line says that the choice waits")
    check(place() == at, "and the ticks stay where they are", (at, place())); close(); u.click_xy(640, 420)
    got = line(TYPED); check(got == CORRECTED.replace("“hi”", '"hi"'), "the choice counts on this page", got)
    check(account() == {}, "control: nothing reached the account", account())
    # Not even who is signed in can be asked.
    u.pg.unroute("**/api/info*"); u.pg.route("**/api/info*", lambda r: r.fulfill(status=503, json={"error": "busy"}))
    docs(here()); u.click_xy(640, 420); settings(); click("dashes"); time.sleep(1); u.shot("settings-unanswered")
    check(waits(), "the line is there too when the server doesn't answer"); close()
    u.pg.unroute("**/api/info*"); u.pg.unroute("**/api/me/settings"); docs(here())
    check(kept("quotes", False), "it reaches the account when that can be read again", account())

    # Addresses and links stay as they are, also while Suggesting.
    for mode in ["editing", "suggesting"]:
        set_all({})
        r = u.ctx.request.post(f"{u.base}/api/files?folder=ada&name={u.unique('c627-links')}.docx", data=with_link("https://a.org/one", "https://b.org/two"))
        setup(r.status == 201, "a file with a link is made", r.status); fid = r.json()["id"]
        docs(f"/docs/?file={fid}&test"); u.click_xy(640, 420); setup("https://a.org/one" in text(), "it is open", text())
        if mode == "suggesting": u.hook("review.trackChanges", value=True); time.sleep(.5)
        u.pg.keyboard.press("Control+End"); time.sleep(.3); typ(" ")
        line("Go https://a.org/foo--bar "); u.pg.keyboard.press("Backspace"); time.sleep(.3); typ(". ")
        got = text().rstrip().split("\n")[-1].rstrip(); check(got == "Go https://a.org/foo--bar.", f"{mode}: an address keeps its hyphens", got)
        got = line("Go https://a.org/wait... ").rstrip(); check(got == "Go https://a.org/wait...", f"{mode}: and its three full stops", got)
        # An address that is put right after it became a link.
        back = lambda n: [(u.pg.keyboard.press("Backspace"), time.sleep(.2)) for _ in range(n)]
        line("Go https://a.org/morx "); back(2); typ("e "); got = text().rstrip().split("\n")[-1].rstrip()
        check(got == "Go https://a.org/more", f"{mode}: morx becomes more", got)
        line("Go https://a.org "); back(1); typ("/more "); got = text().rstrip().split("\n")[-1].rstrip()
        check(got == "Go https://a.org/more", f"{mode}: /more is typed on", got)
        line("Go https://a.org/ones "); [(u.pg.keyboard.press("ArrowLeft"), time.sleep(.1)) for _ in range(3)]; back(1)
        got = text().rstrip().split("\n")[-1].rstrip(); setup(got == "Go https://a.org/oes", "a letter out of the middle", got)
        got = line("https://a.org/it's ").rstrip(); check(got == "https://a.org/it's", f"{mode}: no capital and no curly apostrophe in an address", got)
        u.shot("links-" + mode)
        setup(u.wait_for(lambda: u.snapshot("shell.saved") == "saved" and not u.snapshot("dirty"), 40), "saved", u.snapshot("shell.saved"))
        r = u.ctx.request.get(f"{u.base}/api/files/{fid}"); setup(r.status == 200, "the saved file", r.status); got = links_in(r.body())
        want = [("https://a.org/one", "https://b.org/two"), ("https://a.org/foo--bar",) * 2, ("https://a.org/wait",) * 2,
                ("https://a.org/more",) * 2, ("https://a.org/more",) * 2, ("https://a.org/oes",) * 2, ("https://a.org/it's",) * 2]
        check(got == want, f"{mode}: in the saved file each link goes where it went, or where its words say", got)
        got = line("Red - blue ").rstrip(); setup(got == "Red – blue", "a hyphen between spaces becomes a dash", got)
        u.pg.keyboard.press("Control+z"); time.sleep(.5); typ(" "); got = text().rstrip().split("\n")[-1].rstrip()
        check(got == "Red - blue", f"{mode}: after Undo a second space makes no dash", got)
        set_all({"links": False}); docs(f"/docs/?file={fid}&test"); u.click_xy(640, 420)
        if mode == "suggesting": u.hook("review.trackChanges", value=True); time.sleep(.5)
        want = "Go https://a.org/foo--bar and jane--doe@example.org"
        got = line(want + " ").rstrip(); check(got == want, f"{mode}: links switched off, addresses stay as typed", got)
    set_all({})

    u.sign_in("bob"); docs(); u.click_xy(640, 420)
    typ("First"); got = line(TYPED); check(got == CORRECTED, "another account has its own", got)
sys.exit(1 if FAILS else 0)
