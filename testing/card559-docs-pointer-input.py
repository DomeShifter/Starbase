"""Card 559 in a real browser: the pointer over Docs' comment cards, suggestion card and grey area; a drag from a card; copy in a card."""
import json, os, sys, time
BR = sys.argv[sys.argv.index("--browser") + 1] if "--browser" in sys.argv else os.environ.get("SBK_BROWSER") or "chromium"
from starbase_browser import session
HOOKS = "['starsheets','stardocs','starslides'].find(h=>window[h])"
CUR = "(()=>{const c=[...document.querySelectorAll('canvas')].pop();return c?getComputedStyle(c).cursor:'?'})()"
class P:
    """The page: the test hook, and the shape of the pointer over the canvas."""
    def __init__(s, sess, br): s.s, s.pg, s.br, s.rows = sess, sess.page, br, []; s.base = {}
    def h(s): return s.pg.evaluate(HOOKS)
    def call(s, e):
        h = s.h(); return json.loads(s.pg.evaluate(f"{h}.wait({h}.{e})"))
    def state(s): return s.call("state()").get("ok") or {}
    def run(s, id, **kw):
        r = s.call(f"run({json.dumps(id)},{json.dumps(kw)})")
        if "ok" not in r: print("RUNERR", id, str(r)[:160], flush=True)
        s.zz(.7); return r
    def zz(s, t): s.pg.wait_for_timeout(int(t*1000))
    def cur(s, x, y):
        s.pg.mouse.move(x, y)
        s.pg.evaluate("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>requestAnimationFrame(r))))")
        a = s.pg.evaluate(CUR)
        for _ in range(6):
            s.zz(.03); b = s.pg.evaluate(CUR)
            if a == b: return b
            a = b
        return a
    def quick(s, x, y):
        s.pg.mouse.move(x, y)
        s.pg.evaluate("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))")
        return s.pg.evaluate(CUR)
LONG = " ".join(f"Sentence {i} of a long made-up comment about the picnic." for i in range(1, 9))
bad = []
def want(name, ok, got):
    print(("PASS " if ok else "FAIL ") + f"[{BR}] " + name, "" if ok else str(got)[:400], flush=True)
    if not ok: bad.append(name)
with session(headless=True) as s:
    p = P(s, BR); rq = s.ctx.request; k = s.page.keyboard; m = s.page.mouse
    def new():
        t = int(time.time()*1000); r = rq.post(f"{s.base}/api/new?kind=doc&name=pointer-{BR}-{t}&folder=&token=p{t}"); assert r.ok, r.text()[:200]
        s.goto(f"/docs/?file={r.json()['id']}&test"); p.zz(5); p.call('type("Budget notes for the made-up trip.")'); p.zz(.6)
    def grid(name, box, skip=None, step=(17, 11)):
        x0, y0, x1, y1 = box; n = {}; pts = 0; y = y0+3
        while y < y1-2:
            x = x0+3
            while x < x1-2:
                if not (skip and skip[0] <= x <= skip[2] and skip[1] <= y <= skip[3]):
                    c = p.quick(x, y); pts += 1
                    if c != "default": n.setdefault(c, []).append((round(x), round(y)))
                x += step[0]
            y += step[1]
        s.page.screenshot(path=f"{s.shots}/{name.replace(' ', '-')}-{BR}.png")
        want(f"{name}: {pts} points all arrow", pts > 20 and not n, {c: (len(v), v[:6]) for c, v in n.items()})
    def card():
        b = p.state()["balloons"]; assert b, "no card"; r = b[0]["rect"]; return (r[0], r[1], r[0]+r[2], r[1]+r[3])
    def caret(off):
        p.run("select.range", anchor={"block": 0, "off": off}, focus={"block": 0, "off": off}); a = None
        for _ in range(20):
            m.move(300+_ % 2, 700); p.zz(.15); c = p.state()["caret"]
            if a == c["x"]: break
            a = c["x"]
        return c["x"], c["y"]+c["h"]/2
    new(); x, y = caret(9); pg = p.state()["pages"][0]
    want("page words: text cursor", p.cur(x, y) == "text", p.cur(x, y))
    want("empty part of the page: text cursor", p.cur(x, y+150) == "text", p.cur(x, y+150))
    for nm, gx in (("left", pg[0]-14), ("right", pg[0]+pg[2]+14)): c = p.cur(gx, y+100); want(f"grey {nm} of the page: arrow", c == "default", c)
    # Writing a comment with real keys.
    p.run("select.range", anchor={"block": 0, "off": 7}, focus={"block": 0, "off": 12}); p.run("review.newComment"); p.zz(.8); k.type("A made-up comment"); p.zz(.6)
    b = card(); t = p.state()["text"]; print("card", b)
    # The box you type in is under the 40 px person row and over the button row.
    grid("writing header", (b[0], b[1], b[2], b[1]+42)); grid("writing buttons", (b[0], b[3]-46, b[2], b[3]))
    c = p.cur(b[0]+60, b[1]+58); want("the comment's box: text cursor", c == "text", c)
    m.click(b[2]-70, b[3]-30); p.zz(1); b = card(); print("saved", b, p.state()["selectedText"])
    m.click(x, y+300); p.zz(1); b = card(); grid("saved short card", b)
    sel = p.state()["selectedText"]; m.move(b[0]+8, b[3]-5); p.zz(.2); m.down(); m.move(x+40, y, steps=8); p.zz(.2); got = p.state()["selectedText"]; m.up(); p.zz(.4)
    want("a drag from the card selects no page text", got == sel and p.state()["selectedText"] == sel, (sel, got))
    x2, _ = caret(0); m.move(x2-2, y); p.zz(.2); m.down(); m.move(x2+500, y, steps=12); p.zz(.3); m.up(); p.zz(.4); got = p.state()["selectedText"]
    want("dragging over the page's words still selects them", got == p.state()["text"].strip() and len(got) > 20, got)
    m.click(x, y+300); p.zz(.6); b = card(); m.click(b[0]+70, b[1]+18); p.zz(.8); b2 = card(); want("a click on the name opens the card", b2 != b, (b, b2))
    m.click(b2[0]+60, b2[1]+58); p.zz(.6); print("open", p.state()["shownComment"], p.state()["balloons"], json.dumps(p.run("review.comments"))[:300]); k.press("Control+a"); k.type("Changed words"); p.zz(.6); k.press("Control+a"); k.press("Control+c"); p.zz(.6)
    try: clip = s.page.evaluate("navigator.clipboard.readText()")
    except Exception as e: clip = "unreadable: " + str(e)[:80]
    want("typing in the card stays off the page", p.state()["text"] == t, p.state()["text"])
    k.press("End"); k.press("Control+v"); p.zz(.6)
    got = json.dumps(p.run("review.comments")); want("Ctrl+C and Ctrl+V in the card", "Changed wordsChanged words" in got, (clip, got[:300]))
    # Long card, closed and opened.
    new(); p.run("select.range", anchor={"block": 0, "off": 7}, focus={"block": 0, "off": 12}); p.run("review.newComment", text=LONG); p.zz(1); x, y = caret(30); m.click(x, y+300); p.zz(1)
    b = card(); grid("long card closed", b); m.click(b[0]+60, b[3]-22); p.zz(1); b = card(); grid("long card opened, foot", (b[0], b[3]-26, b[2], b[3]), step=(17, 6)); grid("long card opened, head", (b[0], b[1], b[2], b[1]+42))
    # Minimised comments in a narrow window: the icon and its card lie over the page itself.
    s.page.set_viewport_size({"width": 850, "height": 800}); p.zz(1); new(); p.run("select.range", anchor={"block": 0, "off": 7}, focus={"block": 0, "off": 12}); p.run("review.newComment", text=LONG); p.run("stardocs.commentsMinimise"); p.zz(1); x, y = caret(30); m.click(x, y+300); p.zz(1)
    b = card(); pg = p.state()["pages"][0]; print("narrow", b, pg); want("the icon lies over the page", b[2] <= pg[0]+pg[2] and b[2]-b[0] < 40, b)
    c = p.cur((b[0]+b[2])/2, (b[1]+b[3])/2); want("comment icon: arrow", c == "default", c)
    m.click((b[0]+b[2])/2, (b[1]+b[3])/2); p.zz(1); w = [q["rect"] for q in p.state()["balloons"] if q["rect"][2] > 100]; want("its card opened", bool(w), p.state()["balloons"])
    if w: r = w[0]; grid("card over the page, head", (r[0], r[1], r[0]+r[2], r[1]+42)); grid("card over the page, foot", (r[0], r[1]+r[3]-26, r[0]+r[2], r[1]+r[3]), step=(17, 6))
    p.run("stardocs.commentsExpand"); s.page.set_viewport_size({"width": 1300, "height": 800}); p.zz(1)
    # Suggestion card.
    new(); p.run("review.trackChanges", value=True); p.run("select.range", anchor={"block": 0, "off": 7}, focus={"block": 0, "off": 12}); k.type("plans"); p.zz(.8); x, y = caret(9); m.click(x+2, y); p.zz(1)
    c = p.state().get("suggestionCard"); want("the suggestion's card opened", bool(c), c)
    if c:
        r = c["rect"]; grid("suggestion card", (r[0], r[1], r[0]+r[2], r[1]+r[3])); a = c["accept"]; g = p.cur(a[0]+a[2]/2, a[1]+a[3]/2); want("Accept: arrow", g == "default", g)
        m.click(a[0]+a[2]/2, a[1]+a[3]/2); p.zz(.8); want("Accept still accepts", "plans" in p.state()["text"] and "notes" not in p.state()["text"], p.state()["text"])
print("RESULT", BR, "FAILED" if bad else "all ok", bad)
raise SystemExit(1 if bad else 0)
