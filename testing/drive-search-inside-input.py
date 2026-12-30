#!/usr/bin/env python3
"""Real-input check of card 693 (PR 7): Drive's search says how far the look inside the files is.
  python3 testing/drive-search-inside-input.py --testn N --browser chromium|firefox
Own test server only; it makes its files as ada and puts them in the bin afterwards. The answers of
/api/content-search are held back, made to fail or cut in parts on the way to the page; the last part comes
from the server. Words are typed in the real search box.
 1. nothing matches, answer held: "searching", and "Nothing matches" only after the answer
 2. a hit in the second part: "searching" until then, the file afterwards
 3. the server fails: "couldn't look", Try again (clicked) finds the file
 4. a name matches and the second part fails: the file stays, a note with Try again under it
 5. files that could not be read: never "Nothing matches"
 6. other words typed while an answer is out: only the newest words are asked next, and shown
State: home.empty, home.search_stats.inside; targets home:search_inside, home:search_again, page:error:retry.
STARBASE_THEME=light|dark. Exit 1 on any FAIL."""
import io, json, os, sys, time, urllib.parse, zipfile
sys.path.insert(0, os.path.expanduser("~/.claude/tools")); sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import starbase_ui as ui

W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
MAKE = """async ([name, b64]) => { const b = Uint8Array.from(atob(b64), c => c.charCodeAt(0));
  const r = await fetch('api/files?name=' + encodeURIComponent(name), {method: 'POST', body: b, headers: {'Content-Type': 'application/octet-stream'}});
  return [r.status, (await r.json()).id]; }"""

def docx(text):
    import base64
    b = io.BytesIO()
    with zipfile.ZipFile(b, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("word/document.xml", f'<w:document xmlns:w="{W}"><w:body><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:body></w:document>')
    return base64.b64encode(b.getvalue()).decode()

def main():
    a = sys.argv[1:]; br = a[a.index("--browser") + 1]; testn = int(a[a.index("--testn") + 1])
    th = os.environ.get("STARBASE_THEME", "light"); res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + f"{br}: {n}", "" if ok else d, flush=True)
    with ui.Session(br, testn=testn, outdir="shots", theme=th) as s:
        s.sign_in("ada"); s.open("drive")
        stamp = str(int(time.time())); word = "narwhal" + stamp; ids = []
        for name, text in ((f"si-inside-{stamp}.docx", f"a {word} swims"), (f"{word}-named.docx", "plain words")):
            code, i = s.pg.evaluate(MAKE, [name, docx(text)]); assert code == 201, code; ids.append(i)
        s.hook("home:refresh")
        names = lambda: [f["name"] for f in (s.snapshot("home.files") or [])]
        assert s.wait_for(lambda: any(word in n for n in names()), 30), "the made files are not listed"
        asked, plan, held = [], [], []
        def answer(route):
            q = urllib.parse.parse_qs(urllib.parse.urlparse(route.request.url).query, keep_blank_values=True)
            asked.append((q["q"][0], q.get("after", [""])[0]))
            do = plan.pop(0) if plan else "go"
            if do == "hold": held.append(route)
            elif do == "go": route.continue_()
            elif do == "fail": route.fulfill(status=500, content_type="application/json", body=json.dumps({"error": "server error"}))
            else: route.fulfill(status=200, content_type="application/json", body=json.dumps(do))
        s.pg.route("**/api/content-search*", answer)
        empty = lambda: s.snapshot("home.empty"); inside = lambda: s.snapshot("home.search_stats.inside")
        tg = lambda: s.snapshot("targets") or {}
        shown = lambda: sorted(t for t in tg() if stamp in t)
        pause = lambda ms: s.pg.wait_for_timeout(ms)
        def look(words, *steps):
            asked.clear(); held.clear(); plan[:] = steps
            s.hook("home:search", text=""); pause(300)
            s.click_text("drive:search")
            s.pg.keyboard.type(words, delay=30)
            return s.wait_for(lambda: asked, 15)
        def release():
            for r in held: r.continue_()
            held.clear()
        # 1
        look("zzqq" + stamp, "hold"); pause(700)
        rec("1 answer held: it is looking", empty() == "searching" and inside() == "looking", (empty(), inside()))
        s.shot(f"{br}-{th}-1-looking"); release()
        rec("1 after the answer: nothing matches", s.wait_for(lambda: empty() == "search", 10) and inside() == "done", (empty(), inside()))
        # 2
        look(f"a {word}", {"hits": [], "next": "0"}, "hold")
        rec("2 goes on after the first part", s.wait_for(lambda: len(asked) == 2, 10) and asked[1][1] == "0", asked)
        pause(500); rec("2 between the parts: it is looking", empty() == "searching", (empty(), inside())); release()
        rec("2 the hit of the second part shows", s.wait_for(lambda: empty() is None and inside() == "done" and shown(), 10), (empty(), inside(), shown()))
        # 3
        look(f"a {word}", "fail")
        rec("3 a failure is said", s.wait_for(lambda: empty() == "search_failed" and "page:error:retry" in tg(), 10), (empty(), inside()))
        s.shot(f"{br}-{th}-3-failed")
        if "page:error:retry" in tg(): s.click_text("page:error:retry")
        rec("3 Try again finds the file", s.wait_for(lambda: empty() is None and inside() == "done" and shown(), 10), (empty(), inside(), shown()))
        # 4
        look(word, {"hits": [], "next": "0"}, "hold"); s.wait_for(lambda: held, 10); pause(500)
        rec("4 the named file shows, with a note that it goes on", empty() is None and shown() and "home:search_inside" in tg(), (empty(), shown()))
        s.shot(f"{br}-{th}-4-still-looking")
        for r in held: r.fulfill(status=500, content_type="application/json", body='{"error":"server error"}')
        held.clear()
        rec("4 the failure is said under it", s.wait_for(lambda: inside() == "failed" and "home:search_again" in tg(), 10) and shown(), (inside(), shown()))
        s.shot(f"{br}-{th}-4-failed-note"); n = len(shown())
        if "home:search_again" in tg(): s.click_text("home:search_again")
        rec("4 Try again goes on at that part, and the other file shows too", s.wait_for(lambda: inside() == "done" and len(shown()) > n, 10) and asked[-1][1] == "0" and "home:search_inside" not in tg(), (asked, shown()))
        # 5
        look("zzqq" + stamp, {"hits": [], "unread": 2})
        rec("5 unread files: never nothing matches", s.wait_for(lambda: empty() == "search_failed", 10) and inside() == "unread", (empty(), inside()))
        s.shot(f"{br}-{th}-5-unread")
        # 6
        look("zzqq" + stamp, "hold"); s.pg.keyboard.press("Control+a"); s.pg.keyboard.type("zz"); pause(900)
        s.pg.keyboard.press("Control+a"); s.pg.keyboard.type(word, delay=30); pause(1200)
        rec("6 one question at a time", len(asked) == 1, asked); release()
        rec("6 then the newest words, to the end", s.wait_for(lambda: inside() == "done" and len(shown()) >= 2, 10) and [q for q, _ in asked[1:]] == [word], (asked, inside(), shown()))
        s.pg.unroute("**/api/content-search*")
        for i in ids: s.pg.evaluate("i => fetch('api/files/' + i, {method: 'DELETE'}).then(r => r.status)", i)
    print("ALL PASS" if all(res) else f"{res.count(False)} FAIL", flush=True)
    sys.exit(0 if all(res) else 1)

if __name__ == "__main__":
    main() if "--remote" in sys.argv else sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/drive-search-inside", shots_to=os.path.join(os.getcwd(), "shots")))
